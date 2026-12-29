"""Generate checked Rust calls to a link-time ac.static/1 desktop component."""
from __future__ import annotations

import hashlib
import json
import re
from pathlib import Path

from bindings import TOKEN, storage_keys

HERE = Path(__file__).resolve().parent
# Rust view type -> receipt spelling, field width, typed reader, cache variant.
TYPES = {
    "String": ("str", 16, "read_string", "Str"),
    "i32": ("int", 4, "read_int", "Int"),
    "bool": ("bool", 4, "read_bool", "Bool"),
}
STORAGE = {"ac_rt_storage_get", "ac_rt_storage_set", "ac_rt_storage_version"}
CONTEXT = ["ac_rt_context_" + op for op in ("enter", "leave", "drop")]


def check(condition, message):
    if not condition:
        raise ValueError(message)


def header(receipt):
    check(receipt["abi"] == "ac.static/1", "expected ac.static/1")
    build = receipt["build"]
    check(build["profile"] == "release" and build["target"] == "x86_64-pc-windows-msvc"
          and build["backend"] == "cranelift" and build["opt_level"] == "speed",
          "expected a Windows x64 native release")
    check("module" not in receipt, "loadable module cannot be linked statically")


def link_args(receipt, module_dir: Path, rsp: Path) -> list[str]:
    """Verify COFF inputs and pass one argument per line to rustc's response file."""
    header(receipt)
    base = Path(module_dir).resolve(strict=True)
    link = receipt["link"]
    check(link["objects"] and link["libraries"], "missing static link inputs")
    inputs = link["objects"] + link["libraries"]
    digests = link["sha256"]
    check(set(inputs) == set(digests) and len(set(inputs)) == len(inputs), "invalid link inventory")
    lines = []
    for name in inputs:
        part = Path(name)
        check(not part.anchor and ".." not in part.parts and not re.search(r'[\r\n"]', name),
              f"nonlocal AC link input {name}")
        file = (base / part).resolve(strict=True)
        check(file.is_relative_to(base) and file.is_file(), f"expected local link input {name}")
        check(hashlib.sha256(file.read_bytes()).hexdigest() == digests[name], f"AC hash mismatch: {name}")
        # link.exe does not support nested response files. Rustc can itself
        # switch to one for long commands, so expand all link args in rustc.
        lines.append(f"-Clink-arg={file}")
    rsp = Path(rsp).resolve()
    rsp.write_text("\n".join(lines) + "\n", encoding="utf8")
    return ["@" + str(rsp)]


def abi(receipt, fields, messages):
    """Validate all signatures before emitting any Rust foreign declarations."""
    header(receipt)
    state = receipt["state"]
    size, count = state["size"], len(receipt["cells"])
    dirty_bytes = (count + 7) // 8
    check(state["abi"] == "ac.state/1" and state["align"] == 8 and isinstance(size, int)
          and 0 < size <= 2**31 - 1 and count and state["dirty_bytes"] == dirty_bytes,
          "AC static state layout mismatch")
    check(set(receipt["storage_exports"]) == STORAGE, "AC requires versioned static storage")
    check(receipt.get("context_exports") == CONTEXT, "AC requires isolated root contexts")
    decl = [
        f"const ROOT_BYTES: i32 = {size};",
        f"pub(super) const DIRTY_BYTES: usize = {dirty_bytes};",
        'extern "system" {',
        'fn ac_rt_storage_get(key: *const u8, n: i32, out: *mut u8, cap: i32) -> i32;',
        'fn ac_rt_storage_set(key: *const u8, n: i32, value: *const u8, len: i32) -> i32;',
        'fn ac_rt_storage_version() -> i64;',
    ]
    for symbol in CONTEXT:
        decl.append(f'#[link_name="{symbol}"] fn {symbol[6:]}(root:i64)->i32;')
    for op, signature in (("size", ""), ("release", "root:i64"),
                          ("dirty", "root:i64, out:i64, cap:i32")):
        symbol = state[op + "_entry"]
        check(symbol == f"acmod.state.{op}.v1", f"unexpected state symbol {symbol}")
        decl.append(f'#[link_name="{symbol}"] fn state_{op}({signature}) -> i32;')

    indices, symbols, calls = {}, set(), {}
    for i, cell in enumerate(receipt["cells"]):
        name, symbol = cell["name"], cell["field_entry"]
        check(name in fields and name not in indices, f"unexpected AC field {name}")
        ty, width, _, _ = TYPES[fields[name]]
        check(cell["type"].lower() == ty and cell["width"] == width, f"AC field mismatch {name}")
        check(symbol not in symbols and re.fullmatch(r"acmod\.field\.[0-9]+\.v1", symbol),
              f"invalid AC field symbol {symbol}")
        symbols.add(symbol)
        indices[name] = i
        decl.append(f'#[link_name="{symbol}"] fn f{i}(root:i64,out:i64,cap:i32,status:i64)->i32;')
    check(indices.keys() == fields.keys(), "missing AC fields")

    wrappers = []
    has_init = False
    for row in receipt["entries"]:
        if row["kind"] not in ("init", "handler"):
            continue
        ordinal = row["ordinal"]
        symbol = row["symbol"]
        check(type(ordinal) is int and ordinal >= 0 and symbol == f"acmod.call.{ordinal}.v1"
              and symbol not in symbols, f"invalid AC call symbol {symbol}")
        symbols.add(symbol)
        init = row["kind"] == "init"
        if init:
            check(not has_init, "duplicate AC initializer")
            name, args, raw = "init", [], "state_init"
            has_init = True
        else:
            name = row["msg"]
            check(name in messages and name not in calls, f"unexpected AC message {name}")
            args, raw = messages[name], f"raw_{ordinal}"
            calls[name] = f"call_{ordinal}"
        check(row["payload"] == [TYPES[a][0] for a in args], f"invalid AC payload {name}")
        params, words, formals = ["i64"], ["self.root()"], []
        for i, ty in enumerate(args):
            var = f"a{i}"
            if ty == "String":
                params.extend(["i64", "i32"])
                words.extend([f"{var}.as_ptr() as i64", f"len({var})?"])
                formals.append(f"{var}: &str")
            else:
                params.append("i32")
                formals.append(f"{var}: {ty}")
                words.append(f"i32::from({var})" if ty == "bool" else var)
        check(row["params"] == params and row["result"] == ["i32"], f"AC frame mismatch {name}")
        frame = ", ".join(f"p{i}:{t}" for i, t in enumerate(params))
        decl.append(f'#[link_name="{symbol}"] fn {raw}({frame})->i32;')
        if not init:
            wrappers.append(f"""pub(super) fn {calls[name]}(&mut self, {", ".join(formals)}) -> Result<()> {{
    // SAFETY: the generator verified the frame. Borrowed slices live through the call.
    check("{name}", unsafe {{ {raw}({", ".join(words)}) }})
}}""")
    check(has_init and calls.keys() == messages.keys(), "missing AC static entries")
    decl.append("}")
    decl.append(f"const FIELDS: [Field; {count}] = [" + ", ".join(f"f{i}" for i in range(count)) + "];")
    template = (HERE / "static_guest.rs").read_text(encoding="utf8")
    guest = template.replace("// @static_abi@", "\n".join(decl))
    guest = guest.replace("// @static_handlers@", "\n".join(wrappers))
    return guest, indices, calls


def generate(receipt, source, fields, messages, getters):
    """Return fragments for the independent desktop view emitter."""
    slots = {g.slot: g.ty for g in getters}
    derived = {g.symbol: [] for g in getters}
    check(len(derived) == len(getters) and not fields.keys() & slots.keys()
          and not messages.keys() & derived.keys(), "AC projection collision")
    check("dark_mode" in fields and fields["dark_mode"] == "bool", "missing desktop theme flag")
    for name in [*fields, *messages, *derived, *[g.name for g in getters]]:
        check(re.fullmatch(r"[a-zA-Z_][a-zA-Z_0-9]*", name), f"invalid Rust name {name}")
    guest, index, calls = abi(receipt, fields | slots, messages | derived)
    input_names = set(re.findall(r"\boninput:\s*\.(\w+)", source))
    check(all(messages.get(n) == ["String"] for n in input_names), "unsupported input payload")
    arms = []
    for name, args in messages.items():
        names = [f"a{i}" for i in range(len(args))]
        pattern = "(" + ", ".join(names) + ")" if names else ""
        params = ", ".join(("&" if t == "String" else "") + n for t, n in zip(args, names))
        if name in input_names:
            pattern, params = "(_)", "&auto_ui_runtime::ui::iced::last_input_text()"
        arms.append(f"AppMsg::{name}{pattern} => ac.{calls[name]}({params}),")
    copies = []
    for name, ty in fields.items():
        i = index[name]
        copies.append(f"""if dirty.contains({i}) {{
    let next = ac.{TYPES[ty][2]}({i})?;
    if self.{name} != next {{
        self.{name} = next;
        changed.0[{i // 8}] |= {1 << (i % 8)};
    }}
}}""")
    # Fully expanded expressions reference root fields only. Unknown members
    # are an error: ignoring one would make cached projection values stale.
    projections, masks = [], []
    for ordinal, g in enumerate(getters):
        mask = [0] * receipt["state"]["dirty_bytes"]
        for ref in TOKEN.finditer(g.expression):
            name = ref[1]
            if name is None:
                continue
            check(name in fields, f"unresolved AC projection input {name}")
            i = index[name]
            mask[i // 8] |= 1 << (i % 8)
        masks.append(mask)
        _, _, read, variant = TYPES[g.ty]
        projections.append(f"""pub fn {g.name}(&self) -> {g.ty} {{
    let mut host = self.ac.as_ref().expect("initialized App").lock().unwrap();
    match host.property({ordinal}, |ac| {{
        ac.{calls[g.symbol]}()?;
        ac.{read}({index[g.slot]}).map(AcProperty::{variant})
    }}) {{
        AcProperty::{variant}(v) => v,
        _ => unreachable!("AC property {g.name}"),
    }}
}}""")
    storage = ", ".join(storage_keys(source))
    host = ("mod ac_static {\n" + guest + "\n}\n"
            + f"const AC_STORAGE_KEYS:&[&str]=&[{storage}];\n"
            + "const AC_DEPENDENCIES: &[[u8;ac_static::DIRTY_BYTES]] = &" + json.dumps(masks) + ";\n"
            + (HERE / "static_host.rs").read_text(encoding="utf8"))
    projections.append("""pub fn open_at(path: impl Into<std::path::PathBuf>) -> Result<Self, String> {
    let mut app = Self::__new_uninit();
    let host = AcHost::open_at(path.into())?;
    app.ac = Some(std::sync::Arc::new(std::sync::Mutex::new(host)));
    app.on(AppMsg::Init);
    Ok(app)
}""")
    on = """fn on(&mut self, msg: Self::Msg) {
    let shared = self.ac.get_or_insert_with(|| std::sync::Arc::new(
        std::sync::Mutex::new(AcHost::open().expect("open AC static root")))).clone();
    let mut host = shared.lock().unwrap();
    let refresh = host.epoch == 0 || self.ac_epoch != host.epoch;
    let changed = host.event(|ac| match msg {
        """ + "\n".join(arms) + """
    }, |ac, dirty| {
    let dirty = if refresh { ac_static::Dirty::ALL } else { dirty };
    // AC may replace a string's backing allocation without changing its text.
    // Compare copied values first. A stale clone cannot tell if the host's
    // previous value matched its own, so invalidate all dependencies then.
    let mut changed = if refresh { ac_static::Dirty::ALL }
        else { ac_static::Dirty([0; ac_static::DIRTY_BYTES]) };
    """ + "\n".join(copies) + """
    Ok(changed)
    }).unwrap_or_else(|e| panic!("AC event failed: {e}"));
    self.ac_epoch = host.epoch;
    if changed.contains(""" + str(index["dark_mode"]) + """) {
        theme::set_dark_mode(self.dark_mode);
    }
}"""
    return {
        "host": host,
        "field": "ac: Option<std::sync::Arc<std::sync::Mutex<AcHost>>>, ac_epoch: u64,",
        "init": "ac: None, ac_epoch: 0,",
        "on": on,
        "getters": "\n".join(projections),
    }
