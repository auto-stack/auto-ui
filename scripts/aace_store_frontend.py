"""Project legacy service signatures and view functions into AGE package grammar."""
from pathlib import Path
import re
import subprocess
import time

from aace_app_package import _headers


def canonical(data):
    """The generated checker sees canonical syntax, lowering uses original tokens."""
    changes = []
    metadata = []
    items = _headers("<store>", data)
    for i, item in enumerate(items):
        if item.text == "#" and i + 1 < len(items):
            attr = items[i+1]
            raw = data[item.start:attr.end]
            match = re.fullmatch(rb'#\[\s*api\s*\(\s*method\s*=\s*"([A-Z]+)"\s*,\s*'
                                 rb'path\s*=\s*"([^"\r\n]+)"\s*\)\s*\]', raw)
            if not match or [x.text for x in items[i+2:i+4]] != ["pub", "fn"]:
                raise ValueError(f"expected api metadata on a public function at {item.start}")
            metadata.append(dict(kind="api", method=match[1].decode(), path=match[2].decode(),
                                 function=items[i+4].text, offset=item.start))
            changes.append((item.start, attr.end, b" " * len(raw)))
        elif item.text == "tag" and i + 2 < len(items):
            # AGE already checks the same variant grammar in a message block.
            # Keep the original tag and payload types for actual Store lowering.
            name, body = items[i+1:i+3]
            if body.text != "{":
                raise ValueError("expected event union variants")
            start = items[i-1].start if i and items[i-1].text == "pub" else item.start
            changes.extend([(start, item.end, b"widget"),
                            (body.start, body.start, b"{ msg "), (body.end, body.end, b"}")])
            metadata.append(dict(kind="event-union", name=name.text, offset=item.start))
        elif item.text == "fn" and i + 3 < len(items):
            name, args, body = items[i+1:i+4]
            if args.text == "(" and body.text == "{" and re.fullmatch(
                    rb"\{\s*return\s*;?\s*\}", data[body.start:body.end]):
                # A unit function containing only a bare return is an empty body.
                changes.append((body.start, body.end, b"{}"))
                metadata.append(dict(kind="empty-return", name=name.text, offset=item.start))
        elif item.text == "type" and i + 3 < len(items) and items[i+2].text == "=":
            body = items[i+3]
            if body.text != "{":
                raise ValueError("expected a record body")
            marker = items[i+2]
            changes.append((marker.start, marker.end, b" "))
            start = body.start + 1
            for token in _headers("<record>", data[start:body.end-1]):
                if token.text == ":":
                    changes.append((start+token.start, start+token.end, b" "))
            metadata.append(dict(kind="legacy-record", name=items[i+1].text, offset=item.start))
        elif item.text == "view" and i + 4 < len(items) and items[i+1].text == "fn":
            name, params, body = items[i+2:i+5]
            if params.text != "(" or body.text != "{":
                raise ValueError("expected a named view function")
            # Keep typed parameters, child views and bindings verbatim.
            changes.extend([(item.start, items[i+1].end, b"widget"),
                            (body.start, body.start, b"{ view "), (body.end, body.end, b"}")])
            metadata.append(dict(kind="view-fn", name=name.text, offset=item.start))
    for start, end, replacement in reversed(changes):
        data = data[:start] + replacement + data[end:]
    # Project raw newlines inside string literals and legacy callback event
    # shorthands ($event.target.value, , $0) into canonical AGE syntax.
    def _escape_str(m):
        raw = m.group(0)
        if b"\n" not in raw and b"\r" not in raw:
            return raw
        metadata.append(dict(kind="multiline-str", offset=m.start()))
        return raw.replace(b"\r\n", b"\\n").replace(b"\n", b"\\n").replace(b"\r", b"\\r")

    data = re.sub(rb'f?"(?:\\.|[^"\\])*"', _escape_str, data, flags=re.S)
    for pattern, repl, kind in (
        (rb'(?m)^[ \t]*use\.web\s+component\s+[A-Za-z_]\w*\s+from\s+"[^"\r\n]*"[ \t]*$', b'', 'use-web-component'),
        (rb'\bList<[^>\r\n]+>\.new\s*\(', b'(', 'list-generic-new'),
        (rb'\bList<([^>\r\n]+)>', rb'[]\1', 'list-generic-type'),
        (rb'\$event(?:\.[A-Za-z_][A-Za-z0-9_]*)+', b'$event', 'event-prop-access'),
        (rb'\(\s*\$0(?:\s*,\s*\$[0-9]+)+\s*\)', b'($event)', 'positional-event-tuple'),
        (rb'(,\s*)\$0\b', rb'\1$event', 'positional-event-arg'),
    ):
        updated, count = re.subn(pattern, repl, data)
        if count:
            metadata.append(dict(kind=kind, count=count))
            data = updated
    return data, metadata


def parse_store_module(frontend, path, folder, key):
    from aace_ui import digest, read_tree, require
    path = Path(path)
    require(re.fullmatch(r"[\w.-]+", key), "invalid module key")
    original = path.read_bytes()
    source_hash = digest(path)
    start = time.perf_counter()
    data, metadata = canonical(original)
    checked = path
    if metadata:
        checked = folder / f"{key}.age.at"
        checked.write_bytes(data)
    raw = subprocess.run([frontend, checked], cwd=folder, capture_output=True, timeout=120)
    output = folder / f"{key}.out"
    output.write_bytes(raw.stdout)
    report, end, extra = raw.stdout.decode().replace("\r\n", "\n").partition("\nEND_AST")
    require(raw.returncode == 0 and end and not extra.strip(),
            f"frontend rejected {key}: {report[:340]}")
    require(original == path.read_bytes() and data == checked.read_bytes(), "source changed")
    tree = read_tree(data, report)
    return tree, dict(source=source_hash, ast=digest(output), checked=digest(checked),
                      syntax=metadata, seconds=time.perf_counter()-start)
