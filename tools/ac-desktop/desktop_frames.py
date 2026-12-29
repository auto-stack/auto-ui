"""Fixed ID/shape catalog and Rust argument lowering for ac.host.table/10."""
from pathlib import Path
import re


def catalog():
    rows = (Path(__file__).parent / "desktop_services.txt").read_text("utf8").splitlines()
    if len(rows) != 38:
        raise ValueError("incomplete v10 host table")
    seen = set()
    for i, line in enumerate(rows, start=66):
        ordinal, symbol, signature, capability = line.split()
        if int(ordinal) != i or not re.fullmatch(r"auto\.widget\.\w+\.[a-z-]+\.v1", symbol) or symbol in seen:
            raise ValueError(f"invalid desktop service {line}")
        seen.add(symbol)
        yield symbol, (i, signature, capability, False)


def argument(i, kind):
    # Only the first four arguments live in Frame, even for v10.
    item = f"&a[{i}]" if i < 4 else f"unsafe {{ &(*ptr.cast::<EditorFrame>()).extra[{i-4}] }}"
    return {
        "i32": f"integer({item})? as i32",
        "str": f"unsafe {{ string({item})? }}",
        "bool": f"flag({item})?",
        "f32": f"coordinate({item})?",
    }[kind]


def extensions(ids):
    for name, (i, sig, _, _) in catalog():
        if i not in ids:
            continue
        args, result = sig[1:].split(")->")
        kinds = args.split(",") if args else []
        if len(kinds) > 4 and (i, len(kinds)) not in [(75, 6), (88, 5)]:
            raise ValueError("unsupported wide frame")
        function = name[len("auto.widget."):-3].replace("-", "_").replace(".", "_")
        values = ", ".join(argument(n, kind) for n, kind in enumerate(kinds))
        call = f"crate::__ac_desktop_ops::{function}({values})"
        out = {"str": f"text_reply({call})", "bool": f"boolean({call})",
               "i32": f"Ok(Arg {{kind:2, a:{call} as u32 as u64, b:0}})",
               "i64": f"Ok(Arg {{kind:2, a:{call} as u64, b:0}})"}[result]
        yield i, (len(kinds), out)
