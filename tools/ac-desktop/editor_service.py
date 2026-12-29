"""Emit the subset of editor service IDs explicitly imported by a static root."""
from pathlib import Path
from static_bindings import check

HERE = Path(__file__).resolve().parent
# Stable service indices in ace-native::acmod_host::SERVICES.
# s = UTF-8, i = i32, b = bool, j = JSON response bytes.
LEGACY = (
    "cursor-line:s:i", "cursor-col:s:i", "text:s:s", "set-text:ss:b",
    "selection-len:s:i", "undo:s:b", "redo:s:b", "select-all:s:b",
    "cut:s:b", "copy:s:b", "paste:s:b", "fold-toggle:si:b", "fold-hidden-count:s:i")
EDITOR = (
    "view-snapshot:s:s", "view-restore:ssi:s", "focus:s:b", "read-mode-copy::b",
    "read-mode-select-all::b", "get-selection:s:s", "set-find-highlights:ssi:b",
    "replace-range:siis:b", "replace-batch:ss:b", "extract-outline:ssi:s",
    "resolve-anchor:ssis:s", "schedule-anchor-reveal:ississiiiis:b",
    "cancel-anchor-reveal::b", "reveal-range:siib:b", "parse-json:s:j")
DIALOG = ("open:s:s", "save:s:s")
TYPES = dict(s="str", i="i32", b="bool", j="json")


def catalog():
    for start, tag, items in [(9, "editor", LEGACY), (49, "editor", EDITOR), (64, "dialog", DIALOG)]:
        for number, definition in enumerate(items, start):
            name, args, result = definition.split(":")
            version = 2 if name == "reveal-range" else 1
            symbol = f"auto.widget.{tag}.{name}.v{version}"
            sig = "(" + ",".join(TYPES[t] for t in args) + ")->" + TYPES[result]
            yield symbol, (number, sig)


def imports(receipt):
    abi = receipt["host"]["table_abi"]
    counts = {"ac.host.table/1": 27, "ac.host.table/8": 64, "ac.host.table/9": 66}
    check(abi in counts, f"unsupported desktop editor ABI {abi}")
    services = dict(catalog())
    ids = []
    for row in receipt["host_services"]:
        name = row["symbol"]
        check(name in services, f"unsupported editor service {name}")
        index, signature = services[name]
        capability = "widget.host/1" if index >= 64 else "widget.editor/1"
        check(row.get("capability") == capability, f"expected {capability} for {name}")
        check(row["sig"] == signature and row["suspend"] is False and
              index < counts[abi] and index not in ids, f"incompatible editor import {name}")
        ids.append(index)
    check(ids, "missing editor services")
    return int(abi.rsplit("/", 1)[1]), counts[abi], sorted(ids)


def adapter(receipt):
    abi, count, ids = imports(receipt)
    allowed = " | ".join(map(str, ids))
    source = (HERE / "editor_host.rs").read_text("utf8")
    return source + f"""
#[repr(C)]
struct StaticTable {{
    abi: u32, count: u32, context: i64,
    dispatch: unsafe extern "system" fn(i64,u32,u32,*mut Frame)->i32,
}}
unsafe extern "system" fn checked(ctx:i64,id:u32,seq:u32,p:*mut Frame)->i32 {{
    if !matches!(id, {allowed}) {{
        if let Some(f) = unsafe {{ p.as_mut() }} {{
            f.status = -1103;
            f.out = Arg::default();
        }}
        return -1103;
    }}
    unsafe {{ call(ctx,id,seq,p) }}
}}
static TABLE: StaticTable = StaticTable {{ abi:{abi}, count:{count}, context:0, dispatch:checked }};
unsafe extern "system" {{
    #[link_name="acmod.host.bind.v1"]
    fn install(root:i64,table:i64)->i32;
}}
/// # Safety
/// Requires the active context guard for the newly opened root.
pub unsafe fn bind(root:i64)->Result<(),String> {{
    let rc = unsafe {{ install(root, std::ptr::addr_of!(TABLE) as i64) }};
    if rc==0 {{ Ok(()) }} else {{ Err(format!("editor host binding failed {{rc}}")) }}
}}
"""
