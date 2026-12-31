"""Project-local Rust modules shared by the generated and static desktop hosts."""
import json
import re
import subprocess


def sidecars(pac):
    """Read literal rust_sidecar module lists without admitting unrelated Rust files."""
    tokens = [m[0] for m in re.finditer(
        r'"(?:\\.|[^"\\])*"|//[^\n]*|#[^\n]*|/\*.*?\*/|\w+|\S',
        pac.read_text("utf8"), re.S) if not m[0].startswith(("//", "#", "/*"))]
    if "rust_sidecar" not in tokens:
        return {}
    rest = iter(tokens[tokens.index("rust_sidecar") + 1:])
    first = next(rest, None)
    if (next(rest, None) if first == ":" else first) != "{":
        raise ValueError("expected a literal rust_sidecar block")
    result = {}
    for token in rest:
        if token == "}":
            return result
        if token != "modules":
            continue
        if (next(rest, None), next(rest, None)) != (":", "["):
            raise ValueError("expected a literal rust_sidecar.modules list")
        for entry in rest:
            if entry == "]":
                break
            if entry == ",":
                continue
            if not entry.startswith('"'):
                raise ValueError("expected a literal sidecar path")
            name, _, rel = json.loads(entry).partition(":")
            name, rel = name.strip(), rel.strip().replace("\\", "/")
            if (not re.fullmatch(r"[a-z_][a-zA-Z_0-9]*", name) or name in result
                    or not rel.endswith(".rs") or ":" in rel
                    or any(part in ("", ".", "..") for part in rel.split("/"))):
                raise ValueError(f"invalid Rust sidecar {entry}")
            result[name] = rel
    raise ValueError("unterminated rust_sidecar block")


def checked(project, rel, tracked):
    source = project / rel
    if (rel not in tracked or not source.is_file()
            or not source.resolve().is_relative_to(project.resolve())):
        raise ValueError(f"sidecar must be a tracked file in the package: {rel}")
    return source


def service_modules(back):
    """Pair declared Rust sources with their public Auto ABI, never a directory glob."""
    if back.name != 'back' or back.parent.name != 'src':
        return {}
    project = back.parent.parent
    pac = project / 'pac.at'
    modules = sidecars(pac) if pac.is_file() else {}
    if not modules:
        return {}
    tracked = set(subprocess.check_output(
        ['git', '-C', project, 'ls-files', '-z', '--', '.']).decode('utf8').split('\0'))
    return {name: (checked(project, rel, tracked),
                   checked(project, f'src/back/{name}/mod.at', tracked))
            for name, rel in modules.items()}


def text_imports(name, abi):
    """The checked AC frame has five value slots. Only accept explicit str -> str declarations."""
    result = {}
    source = re.sub(r'//[^\n]*|/\*.*?\*/', ' ', abi.read_text('utf8'), flags=re.S)
    *declarations, tail = source.split(';')
    for decl in declarations:
        match = re.fullmatch(r'\s*pub\s+fn\s+([a-zA-Z_]\w*)\s*\(([^()]*)\)\s*str\s*',
                             decl, flags=re.ASCII)
        if not match:
            raise ValueError(f'unsupported sidecar ABI in {abi}')
        params = match[2].split(',') if match[2].strip() else []
        key = f'{name}.{match[1]}'
        if (key in result or len(params) > 5 or
                any(not re.fullmatch(r'\s*[a-zA-Z_]\w*\s+str\s*', p, re.ASCII) for p in params)):
            raise ValueError(f'invalid sidecar signature {key}')
        result[key] = [len(params)]
    if not result or tail.strip():
        raise ValueError(f'incomplete sidecar ABI in {abi}')
    return result
