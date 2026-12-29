"""Emit the subset of editor service IDs explicitly imported by a static root."""
from pathlib import Path
import desktop_frames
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
DESKTOP = {
    "auto.http.get-json.v1": (1, "(str)->json", "http.client", True),
    "auto.http.post-json.v1": (3, "(str,str)->str", "http.client", True),
    "auto.widget.process.exit.v1": (47, "(i32)->unit", "widget.host/1", False),
    "auto.widget.env.get.v1": (48, "(str)->str", "widget.host/1", False),
}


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
    counts = {"ac.host.table/1": 27, "ac.host.table/7": 49, "ac.host.table/8": 64,
              "ac.host.table/9": 66, "ac.host.table/10": 104}
    check(abi in counts, f"unsupported desktop editor ABI {abi}")
    services = {name: (index, sig, "widget.host/1" if index >= 64 else "widget.editor/1", False)
                for name, (index, sig) in catalog()}
    services.update(DESKTOP)
    services.update(desktop_frames.catalog())
    ids = []
    for row in receipt["host_services"]:
        name = row["symbol"]
        check(name in services, f"unsupported editor service {name}")
        index, signature, capability, suspend = services[name]
        check(row.get("capability") == capability, f"expected {capability} for {name}")
        check(row["sig"] == signature and row["suspend"] is suspend and
              index < counts[abi] and index not in ids, f"incompatible editor import {name}")
        ids.append(index)
    check(ids, "missing editor services")
    return int(abi.rsplit("/", 1)[1]), counts[abi], sorted(ids)


def adapter(receipt):
    abi, count, ids = imports(receipt)
    allowed = " | ".join(map(str, ids))
    source = (HERE / "editor_host.rs").read_text("utf8")
    # Generate only services in the receipt. JSON calls complete inline using
    # the compiled application routes. There is no HTTP client or listener.
    extra = {
        1: (1, 'api_reply(id, s(0)?, "")'),
        3: (2, 'api_reply(id, s(0)?, s(1)?)'),
        47: (1, 'std::process::exit(n(0)? as i32)'),
        48: (1, 'text_reply(std::env::var(s(0)?).unwrap_or_default())'),
    }
    extra.update(desktop_frames.extensions(ids))
    extensions = [i for i in ids if i in extra]
    for marker, arms in [
        ("// @desktop_arities@", [f"{i} => {extra[i][0]}," for i in extensions]),
        ("// @desktop_calls@", [f"{i} => {extra[i][1]}," for i in extensions]),
    ]:
        check(source.count(marker) == 1, "missing desktop dispatcher extension point")
        source = source.replace(marker, "\n        ".join(arms))
    if 1 in ids or 3 in ids:
        source += """
fn api_reply(id: u32, uri: &str, payload: &str) -> Result<Arg, i32> {
    let raw = crate::desktop_api::dispatch(id, uri, payload)?;
    text_reply(String::from_utf8(raw).map_err(|_| FAILURE)?)
}
"""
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
