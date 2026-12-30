"""Experimental one-text AutoUI host. See docs/plans/local-aace-hello.md."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

UI = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(UI.parent / "auto-lang" / "scripts"))
from aace_ui import digest, execute_view, parse_component, require, write_json


def only(nodes, where):
    if len(nodes) != 1:
        raise where.error("expected exactly one child")
    return nodes[0]


def unique(target, key, value, at):
    if key in target:
        raise at.error(f"duplicate {key}")
    target[key] = value


def word(node):
    # Only direct metadata strings can precede the frame separator. All
    # dynamic display text is placed last and may itself contain '|'.
    leaf = only([x for x in node.walk() if x.kind == "str-lit"], node)
    s = leaf.text()
    if node.text() != s or any(ch in s for ch in "\\|\r\n"):
        raise node.error("expected simple metadata string")
    return s


def model_ref(node, fields, ty):
    ref = only([c for c in node.walk() if c.kind == "leading-dot"], node)
    name = ref.one(role="member").text()
    if node.text() != ref.text() or fields.get(name) != ty:
        raise node.error(f"expected .field of type {ty}")
    return name


def project(root):
    """Translate only the explicitly supported grammar, with no text evaluator."""
    # The CLI exposes one line of return data, so a multi-line result could
    # be truncated. Keep this pilot to plain, unescaped strings.
    for token in root.walk():
        if token.kind == "str-lit" and any(c in token.text() for c in "\\\r\n"):
            raise token.error("only single-line unescaped text is supported")
    helpers, components, imports = [], [], set()
    for item in root.children:
        decl = only(item.children, item)
        if decl.kind == "fn-item":
            helpers.append(decl.text())
        elif decl.kind == "age-node-c-item":
            components.append(decl)
        elif decl.kind == "age-use-module-item":
            path = tuple(decl.one(role=r).text() for r in ("module", "name"))
            require(path == ("themes", "themes"), f"unsupported UI dependency {path}")
            names = [c.text() for c in decl.walk() if c.role == "import"]
            require(names and set(names) <= {"Auto", "Solarized"} and
                    not imports and len(names) == len(set(names)), "unknown or repeated theme import")
            imports.update(names)
        else:
            raise decl.error("unsupported declaration")
    node = only(components, root)
    name = node.one(role="name").text()
    for part in node.children:
        if part.role not in {"head", "name", "body"} and part.kind not in ("lbrace", "rbrace"):
            raise part.error("unsupported component parameter")
    members = {}
    for part in node.one(role="body").children:
        m = only(part.children, part)
        if m.kind not in {"age-view-member", "age-design-member", "age-model-member"}:
            raise m.error("static text host does not handle events or other members")
        unique(members, m.kind, m, m)
    require("age-view-member" in members, "missing view")
    fields, init = {}, []
    if "age-model-member" in members:
        for field in members["age-model-member"].children:
            if field.kind in ("ident", "lbrace", "rbrace"):
                continue
            if field.kind != "age-model-field":
                raise field.error("unsupported model member")
            var = field.one(role="field").text()
            ty = field.one(role="ty").text()
            value = field.one(role="init")
            require(ty in ("str", "bool"), f"unsupported model type {ty}")
            if ty == "str":
                word(value)
            else:
                require(value.text() in ("true", "false"), "expected literal bool")
            unique(fields, var, ty, field)
            init.append(f"    let {var} {ty} = {value.text()}")
    design = {}
    if "age-design-member" in members:
        for part in members["age-design-member"].children:
            if part.kind in ("ident", "lbrace", "rbrace"):
                continue
            if part.kind != "age-design-entry":
                raise part.error("unsupported design member")
            key = part.one(role="key").text()
            value = part.one(role="value")
            if key == "theme":
                expr = model_ref(value, fields, "str")
            elif key == "mode":
                cond = value.one(kind="age-if-expr")
                arg = model_ref(cond.one(role="cond"), fields, "bool")
                yes = word(cond.one(role="then").one(role="value"))
                no = word(cond.one(kind="age-if-else").one(role="value"))
                # A string-valued local if expression fails SDK HIR validation.
                # Leave both returns and the condition in the Auto program.
                helpers.append(f"fn ui_mode(flag bool) str {{\n"
                               f"    if flag {{ return {yes} }}\n    return {no}\n}}")
                expr = f"ui_mode({arg})"
            else:
                raise part.error("unsupported design key")
            unique(design, key, expr, part)
    view = members["age-view-member"]
    block = only([c for c in view.walk() if c.kind in ("age-text-item", "age-text-props")], view)
    columns = [c for c in view.walk() if c.kind == "age-element-block"]
    require(len(columns) <= 1 and all(c.one(role="tag").text() == "col" for c in columns),
            "expected an optional single column")
    for element in view.walk():
        if element.kind == "age-view-item":
            c = only(element.children, element)
            if c.kind not in {"age-text-item", "age-text-props", "age-view-entry",
                              "age-view-element"}:
                raise c.error("unsupported view child")
        if element.kind == "age-view-element":
            element.one(kind="age-element-block")
    text = block.one(role="text")
    parts = {}
    parents = {id(child): n for n in view.walk() for child in n.children}
    for entry in (n for n in view.walk() if n.kind == "age-view-entry"):
        owner = parents[id(parents[id(entry)])]
        key = entry.one(role="key").text()
        value = entry.one(role="value")
        if owner is block and key == "selectable":
            expr = value.text()
            require(expr in ("true", "false"), "expected literal selectable")
        elif key == "style" and (owner is block or (columns and owner is columns[0])):
            if owner is not block:
                key = "container"
            expr = word(value)
        else:
            raise entry.error(f"unsupported {key}")
        unique(parts, key, expr, entry)
    helpers.append('fn ui_selectable(flag bool) str {\n'
                   '    if flag { return "yes" }\n    return "no"\n}')
    values = [design.get("theme", '"Auto"'), design.get("mode", '"light"'),
              'ui_selectable(' + parts.get("selectable", "false") + ')',
              parts.get("style", '""'), parts.get("container", '""'), f"({text.text()})"]
    body = '    return "view1|" + ' + ' + "|" + '.join(values)
    program = "\n".join(helpers + ["fn main() Str {", *init, body, "}", ""])
    return name, imports, program


def decode(result, imports):
    tag, theme, mode, selectable, style, container, text = result.split("|", 6)
    require(tag == "view1" and mode in ("dark", "light") and selectable in ("yes", "no")
            and theme in (imports or {"Auto"}), "invalid or undeclared view values")
    return dict(text=text, theme=theme, dark=mode == "dark", selectable=selectable == "yes",
                style=style, container_style=container)


def run(opts):
    work = opts.out
    work.mkdir(parents=True, exist_ok=False)
    root = parse_component(opts.source, opts.profiles, work)
    name, imports, program = project(root)
    value = execute_view(program, opts.cli, opts.sdk, work)
    view = decode(value, imports)
    write_json(work / "view.json", view)
    require(opts.source.read_bytes() == root.source, "author changed during compilation")
    if opts.no_window:
        return view
    win = work / "window.json"
    title = "AACE · AV · " + name
    args = [opts.host, "--evidence", win, "--title", title, "--text", view["text"],
            "--theme", view["theme"], "--style", view["style"],
            "--container-style", view["container_style"], "--hold-ms", str(opts.hold_ms)]
    if view["dark"]:
        args.append("--dark")
    if view["selectable"]:
        args.append("--selectable")
    started = dict(title=title, host_sha256=digest(opts.host))
    with subprocess.Popen(args, cwd=work) as proc:
        try:
            write_json(work / "launched.json", dict(started, pid=proc.pid))
            status = proc.wait(timeout=opts.hold_ms / 1000 + 5 if opts.hold_ms else None)
            require(status == 0, f"host failed ({status})")
        finally:
            if proc.poll() is None:
                proc.kill()
    w = json.loads(win.read_bytes())
    require(w["frames"] > 0 and w["title"] == title and w["pid"] == proc.pid and
            all(w[key] == val for key, val in view.items()), "renderer receipt mismatch")
    return view


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for key in ("source", "profiles", "sdk", "cli", "out", "host"):
        p.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=key != "host")
    p.add_argument("--hold-ms", type=int, default=0, help="zero means wait for close")
    p.add_argument("--no-window", action="store_true", help="verify AAV only")
    opts = p.parse_args()
    if opts.hold_ms < 0 or not (opts.host or opts.no_window):
        p.error("pass --host or --no-window, with nonnegative hold time")
    try:
        print(json.dumps(run(opts), ensure_ascii=False))
    except (ValueError, KeyError, OSError, subprocess.SubprocessError) as exc:
        p.exit(1, f"AutoUI: {exc}\n")


if __name__ == "__main__":
    main()
