"""Bind AC app-local JSON calls directly to the generated api_impl module.

The caller wraps this source in mod desktop_api and checks imported service
IDs at the editor host table. This dispatcher has no network fallback.
"""
from hashlib import sha256
from pathlib import Path
import re


ROUTE = re.compile(
    r'#\[api\(method\s*=\s*"(GET|POST)",\s*path\s*=\s*"(/api(?:/[\w-]+)+)"\)\]\s+'
    r'pub fn (\w+)\(([^)]*)\)\s+(\w+)\s*\{', re.ASCII)
RUST = {"str": "String", "int": "i64", "bool": "bool", "any": "serde_json::Value"}
SIGNATURE = re.compile(r"^pub fn (\w+)\(([^)]*)\)\s*->\s*(\w+)\s*\{", re.M)


def api_module(native: str) -> str:
    """Only accept functions in the generated backend, never UI wrappers."""
    starts = list(re.finditer(r"^pub mod api_impl\s*\{", native, re.M))
    if len(starts) != 1:
        raise ValueError("expected one generated pub mod api_impl")
    start = starts[0].end()
    depth = 1
    # A2R emits conventional Rust string literals and line comments.
    for token in re.finditer(r'//[^\n]*|"(?:[^"\\]|\\.)*"|[{}]', native[start:]):
        depth += (token[0] == "{") - (token[0] == "}")
        if not depth:
            return native[start:start + token.start()]
    raise ValueError("unterminated api_impl")


def arguments(method, fields):
    """Match auto-api-contract/targets/age.rs, which emits raw query values."""
    lines, args = [], []
    if method == "POST":
        lines += ["if !query.is_empty() { return Err(FRAME); }",
                  "#[derive(serde::Deserialize)]", "#[serde(deny_unknown_fields)]",
                  "struct Body {"]
        for i, (name, ty) in enumerate(fields):
            lines.append(f'    #[serde(rename = "{name}")] field{i}: {RUST[ty]},')
            args.append(("&" if ty == "str" else "") + f"body.field{i}")
        lines += ["}", "if !payload.trim_start().starts_with('{') { return Err(FRAME); }",
                  "let body: Body = serde_json::from_str(payload).map_err(|_| FRAME)?;"]
    else:
        if not fields:
            lines.append("if !query.is_empty() { return Err(FRAME); }")
        for i, (name, ty) in enumerate(fields):
            if ty not in ("str", "int"):
                raise ValueError(f"unsupported GET argument {name} {ty}")
            lines.append(f'let value = query.strip_prefix("{name}=").ok_or(FRAME)?;')
            if i + 1 < len(fields):
                # Keep literal '&' and '%' inside paths and file names.
                sep = fields[i + 1][0]
                lines += [f'let end = value.rfind("&{sep}=").ok_or(FRAME)?;',
                          "let query = &value[end + 1..];",
                          f"let field{i} = &value[..end];"]
            else:
                lines.append(f"let field{i} = value;")
            args.append(f"field{i}" + (".parse::<i64>().map_err(|_| FRAME)?" if ty == "int" else ""))
    return lines, ", ".join(args)


def adapter(api: str, native: str) -> str:
    backend = api_module(native)
    signatures = {}
    for name, params, result in SIGNATURE.findall(backend):
        if name in signatures:
            raise ValueError(f"duplicate api_impl function {name}")
        signatures[name] = (params, result)
    routes = list(re.finditer(r"^[ \t]*(#\s*\[\s*api\b)", api, re.M))
    if not routes:
        raise ValueError("empty application API")
    seen, names, arms = set(), set(), []
    for declaration in routes:
        match = ROUTE.match(api, declaration.start(1))
        if not match:
            raise ValueError(f"unsupported application route at offset {declaration.start()}")
        method, path, name, params, result = match.groups()
        if (method, path) in seen or name in names:
            raise ValueError(f"duplicate application route {method} {path} ({name})")
        seen.add((method, path))
        names.add(name)
        fields = []
        for param in params.split(",") if params.strip() else ():
            field = re.fullmatch(r"\s*(\w+)\s+(str|bool|int|any)\s*", param, re.ASCII)
            if not field or any(key == field[1] for key, _ in fields):
                raise ValueError(f"unsupported or duplicate parameter in {name}: {param}")
            fields.append(field.groups())
        if result not in RUST and not (
                re.search(rf"^pub type {result}\s*=\s*\{{", api, re.M) and
                re.search(rf"^pub struct {result}\s*\{{", backend, re.M)):
            raise ValueError(f"unsupported return type in {name}: {result}")
        expected = ", ".join(f"{n}: " + ("&str" if t == "str" else RUST[t]) for n, t in fields)
        if signatures.get(name) != (expected, RUST.get(result, result)):
            raise ValueError(f"native signature mismatch for {name}")
        lines, args = arguments(method, fields)
        lines.append(f"serde_json::to_vec(&crate::api_impl::{name}({args})).map_err(|_| FAILURE)")
        service = 1 if method == "GET" else 3
        arms.append(f'        ({service}, "{path}") => {{\n' +
                    "".join(f"            {line}\n" for line in lines) + "        },\n")
    return dispatcher(arms)


def dispatcher(arms):
    return """const UNSUPPORTED: i32 = -1102;
const DENIED: i32 = -1103;
const FAILURE: i32 = -1107;
const FRAME: i32 = -1108;
#[allow(unused_variables)]
pub(crate) fn dispatch(service: u32, uri: &str, payload: &str) -> Result<Vec<u8>, i32> {
    let route = uri.strip_prefix("auto:app:").ok_or(DENIED)?;
    let (path, query) = route.split_once('?').unwrap_or((route, ""));
    if service == 1 && !payload.is_empty() { return Err(FRAME); }
    match (service, path) {
""" + "".join(arms) + """        _ => Err(UNSUPPORTED),
    }
}
"""


def prepare(receipt: dict, api: Path, native: str) -> str:
    source = api.read_bytes()
    checksums = [m["source_sha256"] for m in receipt["modules"] if m["key"] == "back::api"]
    if checksums != [sha256(source).hexdigest()]:
        raise ValueError("back::api does not match the static receipt")
    return adapter(source.decode("utf8"), native)
