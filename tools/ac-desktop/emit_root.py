"""Generate a checked Rust JSON adapter for a linked AC desktop root."""
import argparse
import json
from pathlib import Path
import re
from static_bindings import CONTEXT, check, header, link_args


def name(value):
    check(isinstance(value, str) and re.fullmatch(r"[a-zA-Z_]\w*", value, re.ASCII),
          f"invalid AC name {value!r}")
    return value


def host_binding(receipt):
    # AC omits both descriptors when no event or initializer imports a service.
    services = receipt.get("host_services", [])
    check(isinstance(services, list), "invalid AC service inventory")
    if not services:
        check("host" not in receipt, "AC host table without services")
        return ""
    host = receipt.get("host")
    check(isinstance(host, dict) and host.get("bind_entry") == "acmod.host.bind.v1",
          "missing AC host binding")
    if any(item["symbol"].startswith("auto.widget.") for item in services):
        from editor_service import imports
        imports(receipt)
        service = "editor_host"
    else:
        check(host.get("table_abi") == "ac.host.table/1", "expected host table v1")
        check(all(item["symbol"] in {"auto.http.get-json.v1", "auto.http.post-json.v1"}
                  for item in services), "expected application API services only")
        service = "calendar_host"
    return f"unsafe {{\n                crate::{service}::bind(context.0)?;\n            }}"


def member_tree(fields, encode, group, *, paths=True):
    """Turn declaration-ordered leaf paths into typed record nodes.

    The wire and the state text tail are both positional. Reopening a
    previously closed group would change the order while reassembling it.
    """
    check(isinstance(fields, list) and 0 < len(fields) <= 65536, "invalid record fields")
    root = {}
    for field in fields:
        path = field["name"]
        check(isinstance(path, str), "invalid record path")
        parts = path.split(".")
        check(len(parts) <= (64 if paths else 1), f"unsupported record path {path}")
        row = root
        for part in parts[:-1]:
            name(part)
            if part in row:
                check(isinstance(row[part], dict) and next(reversed(row)) == part,
                      f"conflicting or reordered record path {path}")
            row = row.setdefault(part, {})
        key = name(parts[-1])
        check(key not in row, f"duplicate record path {path}")
        row[key] = encode(field)

    def emit(node):
        members = []
        for key, value in node.items():
            ty = group(emit(value)) if isinstance(value, dict) else value
            members.append(f'("{key}",{ty})')
        return ",".join(members)

    return emit(root)


def record_members(elem, key, scalar, *, paths=False):
    extent = elem["record_size"]
    check(type(extent) is int and 0 < extent <= 1 << 20, f"invalid aggregate size {key}")
    end = 0

    def encode(field):
        nonlocal end
        member = field["name"]
        offset, width = field["offset"], field["width"]
        check(type(offset) is int and type(width) is int and end <= offset,
              f"invalid AC member offset {member}")
        if field["kind"] == "list" and field["type"] == "list":
            # Only the collection reader serializes a nested list. Its
            # 16-byte Cell is opaque. The JSON array follows in the tail.
            end = offset + 16
            check(not paths and width == 0 and end <= extent,
                  f"invalid AC list slot {member}")
            return "Member::List"
        if field["kind"] == "str" and field["type"] == "str":
            # The pointer and length occupy twelve fixed bytes. Never use
            # those bytes as a scalar or dereference them from this host.
            end = offset + 12
            check(width == 0 and end <= extent, f"invalid AC string slot {member}")
            return "Member::Text"
        end = offset + width
        check(field["kind"] == "scalar" and field["type"] in ("int", "bool", "float", "i64")
              and width == scalar[field["type"]][1] and end <= extent,
              f"unsupported AC member {member}")
        return f'Member::{scalar[field["type"]][0]}({offset})'

    return member_tree(elem["fields"], encode, lambda s: f"Member::Nested(&[{s}])", paths=paths)


def collection_type(cell):
    """Check the declared carrier against the compiler's variant marker."""
    ty = cell["type"]
    opt = re.fullmatch(r"(?:\?(\w+)|Option<(\w+)>)", ty, re.ASCII)
    check(cell.get("optional", False) is bool(opt), f"inconsistent optional carrier {ty}")
    if opt:
        return True, name(opt[1] or opt[2])
    if ty == "List":
        return False, None
    seq = re.fullmatch(r"(?:\[\](\w+)|List<(\w+)>)", ty, re.ASCII)
    check(seq, f"unsupported AC aggregate {ty}")
    return False, name(seq[1] or seq[2])


def wire_schema(fields, leaf=False):
    def atom(kind, ty, width):
        variant = {("scalar", "int", 4): "Int", ("scalar", "i64", 8): "Wide",
                   ("scalar", "bool", 4): "Bool", ("scalar", "float", 4): "Float",
                   ("str", "str", 0): "Text"}.get((kind, ty, width))
        check(variant and type(width) is int, "unsupported record payload member")
        return "Wire::" + variant

    def encode(field):
        if field["kind"] == "list":
            check(not leaf, "nested list in record payload")
            if field["elem_kind"] == "record":
                member = wire_schema(field["elem_fields"], True)
            else:
                member = atom(field["elem_kind"], field["elem_type"], field["elem_width"])
            return f"Wire::List(&{member})"
        return atom(field["kind"], field["type"], field["width"])

    def group(s):
        return f"Wire::Struct(&[{s}])"

    return group(member_tree(fields, encode, group, paths=not leaf))


def generate(receipt, *, required_events=None):
    header(receipt)
    check(not receipt.get("absent_handlers"), "AC package omitted handlers")
    state = receipt["state"]
    size = state["size"]
    check(state["abi"] == "ac.state/1" and state["align"] == 8
          and type(size) is int and 0 < size <= 256 << 20, "invalid AC state size")
    text_context = [sym.replace("ac_rt_", "ac_rt_text_") for sym in CONTEXT]
    text_only = receipt["context_exports"] == text_context
    check(text_only or receipt["context_exports"] == CONTEXT, "per-root context exports required")
    binding = host_binding(receipt)
    decl = []
    mask_size = (len(receipt["cells"]) + 7) // 8
    check(type(state.get("dirty_bytes")) is int and state["dirty_bytes"] == mask_size
          and mask_size <= size, "invalid AC dirty bitmap")
    for op, params in (("size", ""), ("release", "ptr:i64"),
                       ("dirty", "ptr:i64,out:i64,cap:i32")):
        symbol = state.get(op + "_entry")
        check(symbol == f"acmod.state.{op}.v1", "unknown AC state ABI")
        decl.append(f'#[link_name="{symbol}"] fn state_{op}({params})->i32;')
    cells, seen, used = [], set(), set()
    for i, cell in enumerate(receipt["cells"]):
        key, ty = name(cell["name"]), cell["type"]
        sym = cell["field_entry"]
        m = re.fullmatch(r"acmod\.field\.([0-9]+)\.v1", sym)
        check(m and key not in seen and sym not in used, f"invalid cell {key}")
        seen.add(key)
        used.add(sym)
        decl.append(f'#[link_name="{sym}"] fn field{i}(ptr:i64,out:i64,cap:i32,status:i64)->i32;')
        scalar = {"int": ("Integer", 4), "bool": ("Boolean", 4),
                  "float": ("Float", 4), "i64": ("Wide", 8), "Str": ("Text", 16)}
        if "optional" in cell:
            check(cell["optional"] is True and "elements" in cell and "element_entry" in cell
                  and "record" not in cell and "record_entry" not in cell and ty not in scalar,
                  f"invalid optional cell {key}")
        if "record" in cell or "record_entry" in cell:
            rec = cell["record"]
            reader = cell["record_entry"]
            extent = rec["record_size"]
            check(ty not in scalar and name(ty) == rec["type"] and cell["width"] == extent
                  and reader == f"acmod.record.{m[1]}.v1", f"invalid record cell {key}")
            # The raw cell may contain pointers. Read the serialized export.
            decl[-1] = f'#[link_name="{reader}"] fn field{i}(ptr:i64,out:i64,cap:i32,status:i64)->i32;'
            layout = record_members(rec, key, scalar, paths=True)
            descriptor = f'Kind::Record({extent},&[{layout}])'
        elif ty in scalar:
            variant, width = scalar[ty]
            check(cell["width"] == width, f"width mismatch: {key}")
            descriptor = f"Kind::{variant}"
        else:
            check(not text_only, "record lists need the collection context")
            optional, inner = collection_type(cell)
            elem, reader = cell["elements"], cell["element_entry"]
            check(cell["width"] == 16
                  and reader == f"acmod.list.{m[1]}.elem.v1", f"unsupported AC aggregate {key}")
            decl.append(f'#[link_name="{reader}"] fn elem{i}(ptr:i64,index:i32,out:i64,cap:i32,status:i64)->i32;')
            extent = elem["record_size"]
            if elem["kind"] != "record":
                element = {
                    ("scalar", "i64", 8): "Wide",
                    ("scalar", "int", 4): "Integer", ("scalar", "float", 4): "Float",
                    ("scalar", "bool", 4): "Boolean", ("str", "str", 16): "Text",
                    ("dyn", "dyn", 16): "Json", ("object", "object", 16): "Object",
                }.get((elem["kind"], elem["type"], elem["width"]))
                alias = {"Str": "str", "i32": "int", "f32": "float"}.get(inner, inner)
                check(element and not elem["fields"] and not elem["offsets"] and extent == 0
                      and (alias is None or alias == elem["type"])
                      and not (optional and element in ("Json", "Object")),
                      f"unsupported list item {key}")
                carrier = "Optional" if optional else "List"
                descriptor = f'Kind::{carrier}(elem{i},Element::{element})'
            else:
                check(inner and inner not in {*scalar, "str", "i32", "f32", "dyn", "object"},
                      f"untyped record {key}")
                layout = record_members(elem, key, scalar)
                if optional:
                    descriptor = f'Kind::Optional(elem{i},Element::Record({extent},&[{layout}]))'
                else:
                    descriptor = f'Kind::Rows(elem{i},{extent},&[{layout}])'
        cells.append(f'("{key}",field{i},{descriptor})')
    check(cells, "empty AC state")
    # The observer emits one bit per receipt cell, not per field export.
    def queue_ordinal(queue):
        for i, cell in enumerate(receipt["cells"]):
            if cell["name"] == "__age_p_hidden_" + queue:
                check(cell["type"] == "List" and cell["elements"]["kind"] == "str",
                      f"invalid AC {queue} queue")
                return f"Some({i})"
        return "None"

    events, arms, opened = set(), [], False
    for i, row in enumerate(receipt["entries"]):
        if row["kind"] not in ("init", "handler"):
            continue
        symbol = row["symbol"]
        check(row["ordinal"] == i and symbol == f"acmod.call.{i}.v1"
              and row["result"] == ["i32"] and row["thunk"] is None, f"unexpected AC call {symbol}")
        if row["kind"] == "init":
            check(not opened and row["params"] == ["i64"] and not row["payload"], "bad initial frame")
            opened = True
            decl.append(f'#[link_name="{symbol}"] fn state_init(ptr:i64)->i32;')
            continue
        msg = name(row["msg"])
        check(msg not in events, f"duplicate AC event {msg}")
        check(msg != "Init" or not row["payload"], "Init expects no arguments")
        events.add(msg)
        params, values, setup = ["i64"], ["ptr"], []
        check("record_param" not in row or len(row["payload"]) == 1, "bad record arity")
        for j, arg in enumerate(row["payload"]):
            if "record_param" in row:
                check(name(arg) not in ("int", "float", "bool", "str"), f"invalid record message {msg}")
                schema = wire_schema(row["record_param"])
                params.extend(["i64", "i32"])
                setup.append(f"let wire=encode_record(&args[0], &{schema})?;")
                values.extend(["wire.as_ptr() as i64", "wire.len() as i32"])
            elif arg == "str":
                params.extend(["i64", "i32"])
                setup.append(f'let s{j}=args[{j}].as_str().ok_or("{msg}: expected string at {j}")?;')
                values.extend([f"s{j}.as_ptr() as i64", f'i32::try_from(s{j}.len()).map_err(|_| "string too large")?'])
            elif arg == "float":
                params.append("i32")
                values.append(f'float_bits(&args[{j}])?')
            elif arg == "bool":
                params.append("i32")
                values.append(f'i32::from(args[{j}].as_bool().ok_or("{msg}: expected bool at {j}")?)')
            else:
                check(arg == "int", f"unsupported argument {msg}: {arg}")
                params.append("i32")
                values.append(f'args[{j}].as_i64().and_then(|v|i32::try_from(v).ok()).ok_or("{msg}: expected i32 at {j}")?')
        check(params == row["params"], f"frame mismatch for {msg}")
        # Check the entire receipt before omitting private Store adapters.
        # Calls between AC handlers remain ordinary COFF relocations.
        if required_events is not None and msg not in required_events and msg.startswith("St_"):
            continue
        sig = ",".join(f"a{n}:{ty}" for n, ty in enumerate(params))
        decl.append(f'#[link_name="{symbol}"] fn msg{i}({sig})->i32;')
        arms.append(f'("{msg}",{len(row["payload"])}) => {{ {" ".join(setup)} unsafe {{msg{i}({",".join(values)})}} }},')
    # The ABI constructor is mandatory even when the source defines no Init event.
    check(opened, "missing AC state initializer")
    if required_events is not None:
        check(required_events <= events, "missing bound AC event")
    template = Path(__file__).with_name("ac_root.rs").read_text(encoding="utf8")
    if any("record_param" in row for row in receipt["entries"]):
        template += "\n" + Path(__file__).with_name("record_wire.rs").read_text(encoding="utf8")
    if text_only:
        template = template.replace("ac_rt_context_", "ac_rt_text_context_")
    if "Init" not in events:
        template = template.replace('root.on("Init", &[])?;', "")
    return (template.replace("EXPECTED_ROOT_BYTES", str(size))
            .replace("EXPECTED_DIRTY_BYTES", str(mask_size))
            .replace("FOCUS_ORDINAL", queue_ordinal("focus"))
            .replace("NAVIGATION_ORDINAL", queue_ordinal("navigation"))
            .replace("// @bind@", binding)
            .replace("// @abi@", "\n".join(decl))
            .replace("// @cells@", ",\n".join(cells))
            .replace("// @dispatch@", "\n".join(arms)))


def emit(manifest, output, *, api=None, native=None):
    manifest = Path(manifest)
    data = json.loads(manifest.read_text(encoding="utf8"))
    output = Path(output)
    output.mkdir(exist_ok=True, parents=True)
    source = generate(data)
    routes = None
    if "crate::editor_host::bind" in source and any(
            s["symbol"].startswith("auto.http.") for s in data["host_services"]):
        from desktop_api import prepare
        check(api is not None and native is not None, "editor + API needs the checked back::api and native backend")
        routes = prepare(data, Path(api), native)
    rsp = link_args(data, manifest.parent, output / "link.rsp")
    if "crate::editor_host::bind" in source:
        from editor_service import adapter
        if routes is not None:
            (output / "desktop_api.rs").write_text(routes, encoding="utf8")
        (output / "editor_host.rs").write_text(adapter(data), encoding="utf8")
    (output / "ac_root.rs").write_text(source, encoding="utf8")
    return rsp


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("manifest", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--api", type=Path)
    p.add_argument("--native", type=Path)
    args = p.parse_args()
    print(*emit(args.manifest, args.output, api=args.api,
                native=args.native.read_text("utf8") if args.native else None))
