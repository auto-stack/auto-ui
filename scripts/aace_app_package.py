"""Inventory original AutoUI package declarations and resolve named imports.

This pass indexes module headers and balanced source ranges. Function bodies,
component members, expression typing and execution belong to the frontend/VM.
"""
import argparse
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
import re

from aace_ui_package import MANIFEST, _blocks, _property, _string, resolve_theme_imports


# Read bytes so every range remains valid for the original UTF-8 file, including
# non-ASCII comments and CRLF. Strings and comments must hide declaration syntax.
_TOKEN = re.compile(
    rb'''//[^\n]*|/\*.*?\*/|/\*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|'''
    rb'''`(?:\\.|[^`\\])*`|[a-zA-Z_]\w*|\S''', re.S)
_NAME = re.compile(r"[A-Za-z_]\w*", re.ASCII)


@dataclass(frozen=True)
class Token:
    text: str
    start: int
    end: int


def _headers(path, data):
    """Expose imports and declaration headers, folding nested bodies into one token."""
    data.decode("utf-8")
    result, stack = [], []
    closing = {b"{": b"}", b"(": b")", b"[": b"]"}
    for m in _TOKEN.finditer(data, 3 if data.startswith(b"\xef\xbb\xbf") else 0):
        s = m[0]
        if s in (b'"', b"'", b"\x60", b"/*"):
            raise ValueError(f"{path}:{m.start()}: unterminated string or comment")
        if s.startswith((b"//", b"/*")):
            continue
        if s in closing:
            stack.append((s, m.start()))
        elif s in closing.values():
            if not stack or closing[stack[-1][0]] != s:
                raise ValueError(f"{path}:{m.start()}: unmatched {s!r}")
            head, pos = stack.pop()
            if not stack:
                result.append(Token(head.decode(), pos, m.end()))
        elif not stack:
            result.append(Token(s.decode(), m.start(), m.end()))
    if stack:
        raise ValueError(f"{path}:{stack[-1][1]}: unterminated block")
    result.append(Token("", len(data), len(data)))
    return result


def _module(path):
    data = path.read_bytes()
    tokens = _headers(path, data)
    imports, declarations, names = {}, [], set()
    ranges = []
    i = 0

    def take(kind):
        nonlocal i
        token = tokens[i]
        if not (_NAME.fullmatch(token.text) if kind == "identifier" else token.text == kind):
            raise ValueError(f"{path}:{token.start}: expected {kind}, got {token.text!r}")
        i += 1
        return token

    def name():
        token = take("identifier")
        if token.text in names:
            raise ValueError(f"{path}:{token.start}: conflicting declaration/import {token.text}")
        names.add(token.text)
        return token.text

    while tokens[i].text:
        start = tokens[i].start
        if tokens[i].text == "use":
            take("use")
            target = take("identifier").text
            if tokens[i].text == ".":
                take(".")
                target += "." + take("identifier").text
            symbols = []
            if tokens[i].text == ":":
                take(":")
                symbols.append(name())
                while tokens[i].text == ",":
                    take(",")
                    symbols.append(name())
            elif "." in target:
                raise ValueError(f"{path}:{start}: expected named dependency import")
            imports.setdefault(target, []).extend(symbols)
            ranges.append(dict(module=target, start=start, end=tokens[i - 1].end))
        else:
            public = tokens[i].text == "pub"
            if public:
                take("pub")
            kind = take("identifier").text
            if kind not in ("fn", "widget", "node", "style", "type", "enum"):
                raise ValueError(f"{path}:{start}: unsupported package declaration {kind}")
            symbol = name()
            if kind == "fn" or tokens[i].text == "(":
                take("(")
            if kind == "fn" and tokens[i].text != "{":
                if tokens[i].text == "?":
                    take("?")
                while tokens[i].text == "[":
                    shape = take("[")
                    if data[shape.start:shape.end].strip() != b"[]":
                        raise ValueError(f"{path}:{shape.start}: expected [] return type")
                take("identifier")
            if kind == "style":
                take("=")
                if tokens[i].text.startswith('"'):
                    body = tokens[i]
                    i += 1
                else:
                    # Keep references and parameter lists intact for the style resolver.
                    body = take("identifier")
                    if tokens[i].text == "(":
                        tail = take("(")
                        body = Token(body.text, body.start, tail.end)
            else:
                body = take("{")
            declarations.append(dict(kind=kind, name=symbol, public=public, start=start,
                                     body_start=body.start, end=body.end,
                                     signature=data[start:body.start].decode().rstrip()))
        if tokens[i].text == ";":
            take(";")
    return dict(path=str(path), sha256=sha256(data).hexdigest(), bytes=len(data),
                imports=imports, import_ranges=ranges, declarations=declarations,
                exports=[d["name"] for d in declarations if d["public"]])


def _modules(front):
    result = {}
    seen = set()
    for path in sorted(front.glob("*.at")):
        key = path.stem
        if not re.fullmatch(r"[A-Za-z_][\w-]*", key, re.ASCII) or key.casefold() in seen:
            raise ValueError(f"invalid or conflicting module name {key}")
        seen.add(key.casefold())
        result[key] = _module(path)
    return result


def _dependencies(pac, tokens):
    deps = {}
    for i, token in enumerate(tokens):
        if token != "dep":
            continue
        if i + 2 >= len(tokens) or not isinstance(tokens[i + 2], list):
            raise ValueError(f"invalid dependency declaration in {pac}")
        alias, body = tokens[i + 1:i + 3]
        if not isinstance(alias, str):
            raise ValueError(f"invalid package alias in {pac}")
        if alias.startswith('"'):
            alias = _string(alias)
        if not re.fullmatch(r"[A-Za-z_][\w-]*", alias, re.ASCII):
            raise ValueError(f"invalid package alias {alias!r} in {pac}")
        if alias in deps:
            raise ValueError(f"duplicate package dependency {alias}")
        raw = _string(_property(body, "path"))
        if not raw.strip():
            raise ValueError(f"empty dependency path for {alias}")
        root = (pac.parent / raw).resolve(strict=True)
        dep_pac = root / "pac.at"
        data = dep_pac.read_bytes()
        doc = _blocks(data)
        dep = dict(root=str(root), pac=str(dep_pac), pac_sha256=sha256(data).hexdigest(),
                   name=_string(_property(doc, "name")), version=_string(_property(doc, "version")))
        if not (root / MANIFEST).is_file():
            dep["modules"] = _modules(root / "src/front")
            if not dep["modules"]:
                raise ValueError(f"missing front modules for dependency {alias}")
        deps[alias] = dep
    return deps


def _resolve(modules, entry, deps):
    """Validate every sibling, including siblings unreachable from the entry."""
    done, order, active = set(), [], []
    themes = []
    for module in modules.values():
        module["dependencies"] = []
        for target, names in module["imports"].items():
            if target == "themes.themes":
                themes.extend(names)
                continue
            if "." in target:
                alias, key = target.split(".")
                origin = deps.get(alias, {}).get("modules", {}).get(key)
            else:
                origin = modules.get(target)
                module["dependencies"].append(target)
            if origin is None:
                raise ValueError(f"{module['path']}: missing module {target}")
            available = set(origin["exports"])
            # Pre-export UI packages use explicit named imports from siblings
            # with no public declarations. Never grant these across packages or
            # expose unlisted helpers in a module with an explicit interface.
            if "." not in target and not available and names:
                available = {d["name"] for d in origin["declarations"]
                             if d["kind"] in ("fn", "type", "widget", "node")}
                if set(names) <= available:
                    module.setdefault("legacy_imports", {})[target] = names.copy()
            missing = sorted(set(names) - available)
            if missing:
                private = [d["name"] for d in origin["declarations"] if d["name"] in missing]
                reason = f" (private: {private})" if private else ""
                raise ValueError(f"{module['path']}: {target} does not export {missing}{reason}")

    def visit(name):
        if name in active:
            raise ValueError("cyclic module imports: " + " -> ".join(active + [name]))
        if name in done:
            return
        active.append(name)
        for target in modules[name]["dependencies"]:
            visit(target)
        active.pop()
        done.add(name)
        order.append(name)

    visit(entry)
    closure = order.copy()
    for name in modules:
        visit(name)
    return closure, sorted(set(modules) - set(closure)), list(dict.fromkeys(themes))


def _resolve_standalone_widget(entry):
    info = _module(entry)
    widgets = [d["name"] for d in info["declarations"] if d["kind"] == "widget"]
    if not widgets:
        raise ValueError(f"expected src/front/*.at, got {entry}")
    mod_name = entry.stem
    themes_path = (Path(__file__).resolve().parents[1] / "packages/themes").resolve()
    title = f"AutoUI {widgets[0]}"
    raw = entry.read_bytes()
    sha = sha256(raw).hexdigest()
    return {
        "name": f"standalone-{mod_name}",
        "version": "0.1.0",
        "root": str(entry.parent),
        "entry": str(entry),
        "entry_module": mod_name,
        "store": {"module": mod_name, "type": widgets[0]},
        "order": [mod_name],
        "modules": {mod_name: info},
        "themes": {
            "path": str(themes_path),
            "desktop": {"title": title, "window": ""},
        },
        "package_sha256": sha,
    }


def resolve_app(source):
    """Build a JSON-ready source manifest without copying or rewriting any input."""
    source = Path(source).resolve(strict=True)
    if source.is_dir() or source.name == "pac.at":
        root = source if source.is_dir() else source.parent
        entry = root / "src/front/app.at"
    else:
        entry = source
        root = entry.parent.parent.parent
        if entry.suffix != ".at":
            raise ValueError(f"expected src/front/*.at, got {source}")
        if entry.parent != root / "src/front" or not (root / "pac.at").is_file():
            return _resolve_standalone_widget(entry)
    from aace_store_package import is_store, resolve_store
    if is_store(root):
        return resolve_store(root, entry)
    pac = root / "pac.at"
    data = pac.read_bytes()
    doc = _blocks(data)
    modules = _modules(entry.parent)
    if entry.stem not in modules:
        raise ValueError(f"missing application entry {entry}")
    deps = _dependencies(pac, doc)
    order, unused, imported = _resolve(modules, entry.stem, deps)
    themes = resolve_theme_imports(pac, data, imported)
    # Stable across moves of the package. Include all sibling inputs, even
    # unused ones, plus the contents of path dependencies and managed palette.
    inputs = {"pac.at": sha256(data).hexdigest(), "themes": themes["identity_digest"],
              "theme-manifest": themes["manifest_sha256"]}
    inputs.update({f"src/front/{name}.at": m["sha256"] for name, m in modules.items()})
    for alias, dep in deps.items():
        inputs[f"dep/{alias}/pac.at"] = dep["pac_sha256"]
        for name, m in dep.get("modules", {}).items():
            inputs[f"dep/{alias}/src/front/{name}.at"] = m["sha256"]
    material = json.dumps([entry.stem, inputs], sort_keys=True, separators=(",", ":")).encode()
    declarations = [d for m in modules.values() for d in m["declarations"]]
    summary = dict(modules=len(modules), reachable=len(order),
                   source_bytes=sum(m["bytes"] for m in modules.values()),
                   import_groups=sum(len(m["import_ranges"]) for m in modules.values()),
                   imported_names=sum(len(s) for m in modules.values() for s in m["imports"].values()),
                   exports=sum(len(m["exports"]) for m in modules.values()),
                   functions=sum(d["kind"] == "fn" for d in declarations),
                   styles=sum(d["kind"] == "style" for d in declarations),
                   components=sum(d["kind"] in ("widget", "node") for d in declarations))
    return dict(schema="aace.ui-package-input/1", scope="declarations-and-imports",
                name=_string(_property(doc, "name")), version=_string(_property(doc, "version")),
                root=str(root), pac=str(pac), pac_sha256=inputs["pac.at"],
                entry=str(entry), entry_module=entry.stem, modules=modules, order=order,
                unreferenced=unused, dependencies=deps, themes=themes, summary=summary,
                package_sha256=sha256(material).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="UI project, pac.at or entry .at")
    parser.add_argument("--out", type=Path, required=True, help="new manifest JSON file")
    args = parser.parse_args()
    try:
        manifest = resolve_app(args.source)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        with args.out.open("x", encoding="utf-8") as fp:
            json.dump(manifest, fp, ensure_ascii=False, indent=2)
            fp.write("\n")
        print(json.dumps(manifest["summary"]))
    except (OSError, ValueError) as exc:
        parser.exit(1, f"AutoUI package: {exc}\n")


if __name__ == "__main__":
    main()
