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
            if match and [x.text for x in items[i+2:i+4]] == ["pub", "fn"]:
                metadata.append(dict(kind="api", method=match[1].decode(), path=match[2].decode(),
                                     function=items[i+4].text, offset=item.start))
                changes.append((item.start, attr.end, b" " * len(raw)))
            elif re.match(rb'#\[\s*api\b', raw):
                raise ValueError(f"expected api metadata on a public function at {item.start}")
            else:
                metadata.append(dict(kind="attr", offset=item.start))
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
        if raw.startswith(b"/") or (b"\n" not in raw and b"\r" not in raw):
            return raw
        metadata.append(dict(kind="multiline-str", offset=m.start()))
        return raw.replace(b"\r\n", b"\\n").replace(b"\n", b"\\n").replace(b"\r", b"\\r")

    data = re.sub(rb'//[^\n]*|/\*.*?\*/|f?"(?:\\.|[^"\\])*"', _escape_str, data, flags=re.S)
    # Project `is <expr> { <pat> -> { ... } else -> { ... } }` blocks into
    # equivalent if/else chains so AGE still checks every branch body.
    def _project_is_blocks(buf):
        out = bytearray()
        pos = 0
        count = 0
        pat = re.compile(rb'(?m)^([ \t]*)is\s+([A-Za-z_][A-Za-z0-9_.]*)\s*\{')
        while True:
            m = pat.search(buf, pos)
            if not m:
                out.extend(buf[pos:])
                return bytes(out), count
            indent = m.group(1)
            subj = m.group(2)
            # Find matching closing brace (strings are single-line after _escape_str)
            i = m.end()
            depth = 1
            in_str = False
            while i < len(buf) and depth > 0:
                b = buf[i]
                if in_str:
                    if b == 92:  # backslash
                        i += 2
                        continue
                    if b == 34:  # quote
                        in_str = False
                else:
                    if b == 34:
                        in_str = True
                    elif b == 47 and i + 1 < len(buf) and buf[i + 1] == 47:
                        nl = buf.find(b'\n', i)
                        i = len(buf) if nl < 0 else nl + 1
                        continue
                    elif b == 123:  # '{'
                        depth += 1
                    elif b == 125:  # '}'
                        depth -= 1
                i += 1
            if depth != 0:
                out.extend(buf[pos:m.end()])
                pos = m.end()
                continue
            inner = buf[m.end():i - 1]
            arms = []
            j = 0
            ok = True
            while j < len(inner):
                while j < len(inner) and inner[j] in b' \t\r\n':
                    j += 1
                if j >= len(inner):
                    break
                if inner[j:j + 2] == b'//':
                    nl = inner.find(b'\n', j)
                    j = len(inner) if nl < 0 else nl + 1
                    continue
                arrow = inner.find(b'->', j)
                if arrow < 0:
                    ok = False
                    break
                lhs = inner[j:arrow].strip()
                k = arrow + 2
                while k < len(inner) and inner[k] in b' \t\r\n':
                    k += 1
                if k >= len(inner) or inner[k] != 123:
                    ok = False
                    break
                bstart = k
                k += 1
                bdepth = 1
                in_s = False
                while k < len(inner) and bdepth > 0:
                    c = inner[k]
                    if in_s:
                        if c == 92:
                            k += 2
                            continue
                        if c == 34:
                            in_s = False
                    else:
                        if c == 34:
                            in_s = True
                        elif c == 123:
                            bdepth += 1
                        elif c == 125:
                            bdepth -= 1
                    k += 1
                if bdepth != 0:
                    ok = False
                    break
                arms.append((lhs, inner[bstart:k]))
                j = k
            if not ok or not arms:
                out.extend(buf[pos:m.end()])
                pos = m.end()
                continue
            rebuilt = []
            for idx, (lhs, body_b) in enumerate(arms):
                if lhs in (b'else', b'_'):
                    rebuilt.append((b'else ' if idx else b'if true ') + body_b)
                else:
                    kw = b'if ' if idx == 0 else b'else if '
                    rebuilt.append(kw + subj + b' == ' + lhs + b' ' + body_b)
            out.extend(buf[pos:m.start()])
            out.extend(indent + b' '.join(rebuilt))
            pos = i
            count += 1

    data, is_count = _project_is_blocks(data)
    if is_count:
        metadata.append(dict(kind='is-match', count=is_count))

    for pattern, repl, kind in (
        (rb'(?m)^[ \t]*use\.web\s+component\s+[A-Za-z_]\w*\s+from\s+"[^"\r\n]*"[ \t]*$', b'', 'use-web-component'),
        (rb'(?m)^([ \t]*(?:pub\s+)?fn\s+[A-Za-z_]\w*\s*\([^)\r\n]*\)[^;{\r\n]*);[ \t]*$', rb'\1 {}', 'extern-sidecar-fn'),
        (rb'(?m)^([ \t]*)return[ \t]*$', rb'\1return 0', 'bare-return'),
        (rb'(?m)^([ \t]*)(?:\.?[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*)\[[^\]\r\n]+\]\.[A-Za-z_]\w*[ \t]*=[ \t]*(.+)$', rb'\1_idx_field = \2', 'index-field-assign'),
        (rb',([ \t]*\r?\n[ \t]*\))', rb'\1', 'trailing-call-comma'),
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


def _chunk_large_module(data, limit=180_000):
    """Split a very large .at module into valid <limit-byte chunks for ui-frontend."""
    from aace_store_package import lex, Reader
    toks = lex(data)
    r = Reader(toks)
    chunks = []
    buf = bytearray()

    def flush():
        if buf:
            chunks.append(bytes(buf))
            buf.clear()

    def emit_piece(piece):
        if len(buf) + len(piece) > limit and buf:
            flush()
        buf.extend(piece)
        buf.append(10)

    def split_block_items(inner_bytes, prefix, suffix):
        ir = Reader(lex(inner_bytes))
        cur = bytearray()
        while ir.peek():
            st = ir.tokens[ir.at].start
            while ir.peek():
                t = ir.peek()
                if t in ("{", "(", "["):
                    ir.block(t)
                    if t == "{":
                        if ir.peek() == "else":
                            ir.take("else")
                            continue
                        break
                else:
                    ir.take()
                    if ir.peek() and ir.tokens[ir.at].newline and ir.peek() not in ("{", "else", "->"):
                        break
            en = ir.tokens[ir.at - 1].end
            item_b = inner_bytes[st:en]
            if len(prefix) + len(cur) + len(item_b) + len(suffix) > limit and cur:
                chunks.append(prefix + bytes(cur) + suffix)
                cur.clear()
            cur.extend(item_b)
            cur.append(10)
        if cur:
            chunks.append(prefix + bytes(cur) + suffix)

    while r.peek():
        st = r.tokens[r.at].start
        if r.accept("#"):
            r.block("[")
        r.accept("pub")
        kind = r.take()
        if kind == "design" and r.peek() == "{":
            r.block()
        elif kind in ("widget", "store", "fn", "type", "tag"):
            wname = r.name()
            if r.peek() == "(":
                r.block("(")
            if kind == "fn" and r.peek() not in ("{", ";"):
                r.typename()
            if kind == "type":
                r.accept("=")
            if kind == "fn" and r.peek() == ";":
                r.take(";")
            else:
                b_start = r.tokens[r.at].start
                body_toks = r.block()
                b_end = r.tokens[r.at - 1].end
                if kind in ("widget", "store") and (b_end - st) > limit:
                    flush()
                    br = Reader(body_toks)
                    while br.peek():
                        mst = br.tokens[br.at].start
                        mkey = br.name()
                        if mkey in ("view", "msg") and br.peek() != "{":
                            br.name()
                        mbody = br.block()
                        men = br.tokens[br.at - 1].end
                        sec_b = data[mst:men]
                        if len(sec_b) + 64 <= limit:
                            chunks.append(f"widget {wname} {{\n".encode() + sec_b + b"\n}\n")
                        elif mkey == "on":
                            inner = data[mbody[0].start:mbody[-1].end] if mbody else b""
                            split_block_items(inner, f"widget {wname} {{ on {{\n".encode(), b"\n} }\n")
                        elif mkey == "view":
                            inner = data[mbody[0].start:mbody[-1].end] if mbody else b""
                            split_block_items(inner, f"widget {wname} {{ view {{ col {{\n".encode(), b"\n} } }\n")
                        else:
                            chunks.append(f"widget {wname} {{\n".encode() + sec_b + b"\n}\n")
                    r.accept(";")
                    continue
        else:
            r.line()
        r.accept(";")
        en = r.tokens[r.at - 1].end
        emit_piece(data[st:en])
    flush()
    return chunks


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
    if raw.returncode != 0 and "source exceeds frontend byte limit" in report:
        chunks = _chunk_large_module(data)
        require(bool(chunks), f"frontend rejected {key}: unable to chunk oversized source")
        combined = bytearray()
        for ci, chunk in enumerate(chunks):
            cpath = folder / f"{key}.chunk{ci}.age.at"
            cpath.write_bytes(chunk)
            craw = subprocess.run([frontend, cpath], cwd=folder, capture_output=True, timeout=120)
            crep, cend, cext = craw.stdout.decode().replace("\r\n", "\n").partition("\nEND_AST")
            require(craw.returncode == 0 and cend and not cext.strip(),
                    f"frontend rejected {key}[chunk {ci}/{len(chunks)}]: {crep[:340]}")
            combined.extend(craw.stdout)
        output.write_bytes(bytes(combined))
        require(original == path.read_bytes(), "source changed")
        metadata = list(metadata) + [dict(kind="chunked-frontend", chunks=len(chunks))]
        return None, dict(source=source_hash, ast=digest(output), checked=digest(checked),
                          syntax=metadata, seconds=time.perf_counter()-start)
    require(raw.returncode == 0 and end and not extra.strip(),
            f"frontend rejected {key}: {report[:340]}")
    require(original == path.read_bytes() and data == checked.read_bytes(), "source changed")
    tree = read_tree(data, report)
    return tree, dict(source=source_hash, ast=digest(output), checked=digest(checked),
                      syntax=metadata, seconds=time.perf_counter()-start)
