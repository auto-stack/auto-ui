"""Resolve the generated component's theme imports for AAV, AAC and AA2R."""
from hashlib import sha256
import json
from pathlib import Path
import re

OFFICIAL = Path(__file__).resolve().parents[1] / "packages/themes"
MANIFEST = "theme-package.json"
# The managed package version and schema match auto-ui-tools/src/theme_package.rs.
IDENTITY = dict(owner="auto-ui", package="themes", version="0.2.0", schema=1, module="themes")


def _unique(items):
    result = {}
    for key, value in items:
        if key in result:
            raise ValueError(f"duplicate theme package key {key}")
        result[key] = value
    return result


# Only the literal path and theme data blocks need decoding here. Quoted values
# (notably hex colours) are tokens in their own right, never comment prefixes.
_TOKENS = re.compile(r'"(?:\\.|[^"\\])*"|#[^\n]*|//[^\n]*|/\*.*?\*/|[\w.-]+|\S', re.S)


def _blocks(data):
    root = []
    stack = [root]
    for match in _TOKENS.finditer(data.decode("utf-8-sig")):
        token = match[0]
        if token.startswith(("#", "//", "/*")):
            continue
        if token == "{":
            block = []
            stack[-1].append(block)
            stack.append(block)
        elif token == "}":
            if len(stack) == 1:
                raise ValueError("unmatched package brace")
            stack.pop()
        elif token == '"' or token == "/":
            raise ValueError("invalid package token")
        else:
            stack[-1].append(token)
    if len(stack) != 1:
        raise ValueError("missing package closing brace")
    return root


def _string(token):
    if not isinstance(token, str) or not token.startswith('"'):
        raise ValueError(f"expected a quoted theme package value, got {token!r}")
    return json.loads(token)


def _property(block, key):
    if not isinstance(block, list):
        raise ValueError(f"expected a block containing {key}")
    values = [block[i + 2] for i in range(len(block) - 2)
              if block[i] == key and block[i + 1] == ":"]
    if len(values) != 1:
        raise ValueError(f"expected one {key} in theme package, got {len(values)}")
    return values[0]


def _dependency(pac, data):
    blocks = _blocks(data)
    matches = []
    for i, token in enumerate(blocks):
        if token != "dep":
            continue
        if i + 2 >= len(blocks) or not isinstance(blocks[i + 2], list):
            raise ValueError(f"invalid dep in {pac}")
        alias, block = blocks[i + 1:i + 3]
        if "path" not in block and alias not in ("themes", '"themes"'):
            continue
        raw = _string(_property(block, "path"))
        if not raw.strip():
            raise ValueError(f"empty dependency path in {pac}")
        directory = (pac.parent / raw).resolve()
        # Like the desktop package loader, also detect aliased snapshots.
        if alias in ("themes", '"themes"') or (directory / MANIFEST).is_file():
            matches.append(directory)
    if len(matches) > 1:
        raise ValueError(f"ambiguous theme dependencies in {pac}")
    return matches[0] if matches else None


def _backgrounds(data, families):
    declarations = _blocks(data)
    result = {}
    for i, token in enumerate(declarations):
        if token != "pub" or declarations[i + 1:i + 2] != ["theme"]:
            continue
        if i + 4 >= len(declarations):
            raise ValueError("incomplete public theme declaration")
        name = declarations[i + 2]
        if (not isinstance(name, str) or name in result or name not in families
                or declarations[i + 3] != "="):
            raise ValueError(f"unexpected theme declaration {name}")
        start = i + 4
        # Official families provide an explicit background in both modes,
        # including derived themes declared with extend("Parent", {...}).
        if declarations[start] == "extend":
            if (start + 5 >= len(declarations) or declarations[start + 1] != "("
                    or _string(declarations[start + 2]) not in result
                    or declarations[start + 3] != "," or declarations[start + 5] != ")"):
                raise ValueError(f"invalid base theme for {name}")
            start += 4
        modes = _property(declarations[start], "modes")
        result[name] = {}
        for mode in families[name]["modes"]:
            node = _property(modes, mode)
            for key in ("tokens", "colors", "background"):
                node = _property(node, key)
            color = _string(node)
            if not re.fullmatch(r"#[a-fA-F0-9]{6}", color):
                raise ValueError(f"invalid theme background for {name}/{mode}")
            result[name][mode] = color
    if result.keys() != families.keys():
        raise ValueError("theme declarations disagree with manifest")
    return result


def _digests(files, families):
    # Keep byte ordering and separators in sync with design_tokens/theme_package.rs.
    content = sha256()
    for path, data in sorted(files.items()):
        content.update(path.encode() + b"\0" + data)
    material = "\x1f".join(f"{key}={value}" for key, value in IDENTITY.items())
    for name, family in sorted(families.items()):
        modes = ",".join(sorted(family["modes"]))
        material += f"\x1efamily={name}:modes={modes}|default={family['default']}"
    digest = content.hexdigest()
    return digest, sha256(material.encode() + b"\0" + digest.encode()).hexdigest()


def _package(directory):
    directory = directory.resolve(strict=True)

    def read(name):
        path = directory / name
        if path.resolve(strict=True).parent != directory:
            raise ValueError(f"theme package path escapes root: {name}")
        return path.read_bytes()

    manifest = read(MANIFEST)
    doc = json.loads(manifest, object_pairs_hook=_unique)
    if not isinstance(doc, dict):
        raise ValueError("invalid theme package manifest")
    for key, expected in IDENTITY.items():
        if doc.get(key) != expected or type(doc[key]) is not type(expected):
            raise ValueError(f"wrong theme package {key}")
    try:
        hashes = _unique((entry["path"], entry["sha256"]) for entry in doc["files"])
        families = _unique((entry["name"], entry) for entry in doc["families"])
        if not families or any(sorted(f["modes"]) != ["dark", "light"]
                               or f["default"] not in f["modes"] for f in families.values()):
            raise ValueError("invalid theme families or modes")
    except (KeyError, TypeError) as exc:
        raise ValueError("invalid theme package manifest") from exc
    if hashes.keys() != {"pac.at", "themes.at"}:
        raise ValueError("invalid theme package file list")
    files = {name: read(name) for name in hashes}
    for name, data in files.items():
        if sha256(data).hexdigest() != hashes[name]:
            raise ValueError(f"theme package sha256 mismatch: {name}")
    pac = _blocks(files["pac.at"])
    if (_string(_property(pac, "name")) != doc["package"]
            or _string(_property(pac, "version")) != doc["version"]):
        raise ValueError("theme package pac.at identity mismatch")
    content, identity = _digests(files, families)
    return dict(IDENTITY, path=str(directory / "themes.at"), sha256=hashes["themes.at"],
                manifest_sha256=sha256(manifest).hexdigest(), content_digest=content,
                identity_digest=identity, backgrounds=_backgrounds(files["themes.at"], families))


def official_themes():
    """Load the managed package used as the desktop renderer's palette reference."""
    return _package(OFFICIAL)


def _window(data):
    tokens = _blocks(data) if data else []
    settings = {key: _string(_property(tokens, key)) for key in ("title", "window") if key in tokens}
    if "title" in settings and any(ord(c) < 32 for c in settings["title"]):
        raise ValueError("invalid window title")
    if "window" in settings and not re.fullmatch(r"fit|[0-9]+[xX][0-9]+", settings["window"]):
        raise ValueError("unsupported window size")
    return settings


def resolve_themes(source, root):
    """Return JSON-ready dependency evidence bound to this source and generated AST."""
    source = Path(source).resolve(strict=True)
    if root.source != source.read_bytes():
        raise ValueError("theme resolver received an AST for different source bytes")
    imports = []
    for item in root.children:
        decl = item.one()
        if decl.kind != "age-use-module-item":
            continue
        path = tuple(decl.one(role=r).text() for r in ("module", "name"))
        names = [n.text() for n in decl.walk() if n.role == "import"]
        if path != ("themes", "themes") or imports or not names or len(set(names)) != len(names):
            raise decl.error("unsupported or repeated theme import")
        imports.extend(names)
    pac = next((d / "pac.at" for d in source.parents if (d / "pac.at").is_file()), None)
    data = pac.read_bytes() if pac else None
    return resolve_theme_imports(pac, data, imports)


def resolve_theme_imports(pac, data, imports):
    """Validate a resolved set of theme names against the same pac.at bytes."""
    directory = _dependency(pac, data) if pac else None
    if imports and directory is None:
        raise ValueError("use themes.themes requires a pac.at theme dependency")
    package = _package(directory) if directory else official_themes()
    # A vendored snapshot may be relocated. A manifest rewritten to bless
    # modified colours cannot replace the palette embedded in the renderer.
    if directory and directory != OFFICIAL:
        if package["identity_digest"] != official_themes()["identity_digest"]:
            raise ValueError("theme dependency differs from the official package")
    missing = set(imports) - package["backgrounds"].keys()
    if missing:
        raise ValueError(f"unknown theme imports: {sorted(missing)}")
    return dict(package, desktop=_window(data), imports=imports, pac=str(pac) if pac else None,
                pac_sha256=sha256(data).hexdigest() if pac else None)
