//! PLAN-216: `use.web <fn>[, <fn>] from "<path>"` ports of a checked Web route.
//!
//! The route page keeps its `use.web` imports as written. Before projection the
//! host (AutoUI) resolves every imported name against the Web target and hands
//! AutoLang one binding per (module, written path, name):
//!
//! - a local Auto function of the selected port (`X.web.at` wins over `X.at`,
//!   the same target rule as the ext copy) becomes a `Local` binding and the
//!   port file travels as a sibling unit of the page closure;
//! - a name the port forwards to a Web (ES module) export, or a direct `.ts`
//!   import, becomes a `Host` binding whose signature is read from the export;
//! - anything else is `Unresolved`, which the binder reports as a named
//!   rejection (`source.use-web.signature`). A `.vm.at` file is never selected.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use ace_core::source::packages::PackageModuleInput;
use ace_core::source::web_imports::{
    AgeWebBinding, AgeWebHostFn, AgeWebImports, AgeWebResolution, AgeWebType,
};

/// The Web ports of one page closure.
#[derive(Default)]
pub struct WebPortPlan {
    /// The bindings the page closure's compile runs under.
    pub imports: AgeWebImports,
    /// Host export modules the page imports (project-root relative, `/`).
    pub export_modules: BTreeSet<String>,
}

/// One `use.web <fn>[, <fn>] from "<path>"` statement.
#[derive(Debug, PartialEq)]
pub struct WebFnImport {
    pub syms: Vec<String>,
    pub path: String,
}

/// The `use.web` **function** imports of a module (the component, composable
/// and `refs:` spellings are not function imports and are skipped).
pub fn scan_web_fn_imports(source: &str) -> Vec<WebFnImport> {
    if !source.contains("use.web") {
        return Vec::new();
    }
    source
        .lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix("use.web")?;
            if !rest.starts_with(char::is_whitespace) {
                return None;
            }
            let rest = rest.trim_start();
            // `use.web component X from` / `use.web composable useT from`.
            let is_named_kind = ["component", "composable"].iter().any(|kind| {
                rest.strip_prefix(kind)
                    .is_some_and(|after| after.starts_with(char::is_whitespace))
            });
            if is_named_kind {
                return None;
            }
            let (names, tail) = split_from(rest)?;
            let syms = names
                .split(',')
                .map(|sym| sym.trim())
                .map(|sym| sym.chars().all(is_ident).then(|| sym.to_string()))
                .collect::<Option<Vec<_>>>()?;
            // A `refs:` list binds local names, not a function.
            let path = tail.strip_prefix('"')?.split('"').next()?;
            (!syms.is_empty() && !path.is_empty()).then_some(WebFnImport {
                syms,
                path: path.to_string(),
            })
        })
        .collect()
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Split `<names> from <path literal>` at the statement's ` from ` word.
fn split_from(rest: &str) -> Option<(&str, &str)> {
    // The first ` from ` follows the names; a path never contains the word.
    let index = rest.find(" from ")?;
    let names = rest[..index].trim_end();
    Some((names, rest[index + " from ".len()..].trim_start()))
}

/// Resolve the Web ports of `units` (the entry unit first). Port files that
/// supply a local function are appended as sibling units; `Ok(None)` means the
/// closure declares no function import and needs no host scope.
pub fn resolve_web_ports(
    root: &Path,
    units: &mut Vec<PackageModuleInput>,
) -> Result<Option<WebPortPlan>, String> {
    if !units
        .first()
        .is_some_and(|unit| unit.source.contains("use.web"))
    {
        return Ok(None);
    }
    let mut plan = WebPortPlan::default();
    let mut port_ids: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut index = 0usize;
    while index < units.len() {
        let key = format!("{}::{}", units[index].package, units[index].id);
        let imports = scan_web_fn_imports(&units[index].source);
        for import in imports {
            for name in &import.syms {
                let resolution =
                    resolve_name(root, units, &import.path, name, &mut plan, &mut port_ids)
                        .map_err(|error| format!("ace.web-port: {key}: {error}"))?;
                plan.imports.bindings.push(AgeWebBinding {
                    module: key.clone(),
                    path: import.path.clone(),
                    name: name.clone(),
                    resolution,
                });
            }
        }
        index += 1;
    }
    Ok(Some(plan))
}

fn resolve_name(
    root: &Path,
    units: &mut Vec<PackageModuleInput>,
    written: &str,
    name: &str,
    plan: &mut WebPortPlan,
    port_ids: &mut BTreeMap<PathBuf, String>,
) -> Result<AgeWebResolution, String> {
    let target = locate(root, written)?;
    if !target.extension().is_some_and(|ext| ext == "at") {
        let signature = read(&target, written).and_then(|text| parse_ts_export(&text, name));
        return Ok(match signature {
            Ok(signature) => host_binding(root, &target, name, signature, plan),
            Err(reason) => AgeWebResolution::Unresolved { reason },
        });
    }
    let source = read(&target, written)?;
    if source.lines().any(|line| declares_fn(line, name)) {
        let id = match port_ids.get(&target) {
            Some(id) => id.clone(),
            None => {
                let id = fresh_port_id(&target, units);
                // The package-face preparation a page unit gets, plus the
                // desktop lane's promotion of top-level helpers to public.
                let prepared = super::ace_source_prep::prepare_package_source(root, &source);
                let prepared =
                    super::ace_source_prep::fold_local_style_declarations(&prepared, root);
                let prepared = super::ace_widget_packages::promote_module_fns_to_public(
                    &super::ace_widget_packages::normalize_legacy_json_import(prepared),
                );
                port_ids.insert(target.clone(), id.clone());
                units.push(PackageModuleInput {
                    package: "app".into(),
                    version: "1.0.0".into(),
                    id: id.clone(),
                    source: prepared,
                    provider: None,
                });
                id
            }
        };
        return Ok(AgeWebResolution::Local { module: id });
    }
    // A forwarding port hands the name to a Web export.
    let Some(forwarded) = scan_web_fn_imports(&source)
        .into_iter()
        .find(|import| import.syms.iter().any(|sym| sym == name))
        .map(|import| import.path)
    else {
        return Ok(AgeWebResolution::Unresolved {
            reason: format!(
                "`{}` declares no function `{name}` and forwards no Web export for it",
                relative(root, &target)
            ),
        });
    };
    let signature = locate(root, &forwarded).and_then(|export| {
        read(&export, &forwarded)
            .and_then(|text| parse_ts_export(&text, name))
            .map(|signature| (export, signature))
    });
    Ok(match signature {
        Ok((export, signature)) => host_binding(root, &export, name, signature, plan),
        Err(reason) => AgeWebResolution::Unresolved {
            reason: format!("`{name}` forwarded to `{forwarded}`: {reason}"),
        },
    })
}

fn read(path: &Path, written: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("`{written}`: {error}"))
}

fn host_binding(
    root: &Path,
    export: &Path,
    name: &str,
    signature: TsExport,
    plan: &mut WebPortPlan,
) -> AgeWebResolution {
    let export_module = relative(root, export);
    plan.export_modules.insert(export_module.clone());
    AgeWebResolution::Host(AgeWebHostFn {
        export_module,
        export_name: name.to_string(),
        params: signature.params,
        result: signature.result,
        asynchronous: signature.asynchronous,
    })
}

/// `fn <name>(` / `pub fn <name>(` at the start of a line.
fn declares_fn(line: &str, name: &str) -> bool {
    let rest = line.trim_start();
    let rest = rest.strip_prefix("pub ").unwrap_or(rest);
    rest.strip_prefix("fn ")
        .filter(|rest| rest.starts_with(name))
        .is_some_and(|rest| rest[name.len()..].trim_start().starts_with('('))
}

fn fresh_port_id(target: &Path, units: &[PackageModuleInput]) -> String {
    let stem = target
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("web_port");
    let mut base: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if base.as_bytes().first().is_some_and(|b| b.is_ascii_digit()) {
        base.insert_str(0, "m_");
    }
    (1..)
        .map(|suffix| {
            if suffix == 1 {
                base.clone()
            } else {
                format!("{base}_{suffix}")
            }
        })
        .find(|id| {
            !units
                .iter()
                .any(|unit| unit.package == "app" && unit.id == *id)
        })
        .expect("a fresh port id")
}

/// Where a written import path lands on the Web target: the project root,
/// then `src/front`. A `.at` path prefers its `.web.at` adapter.
fn locate(root: &Path, written: &str) -> Result<PathBuf, String> {
    let written_path = Path::new(written);
    if written_path.is_absolute()
        || written_path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(format!(
            "`{written}` must stay inside the project: absolute paths and `..` are not Web ports"
        ));
    }
    // Apply the target rule before probing either the adapter or the plain
    // file. This is also the path used by a forwarding port. Windows may
    // fold the case and ignore trailing spaces or dots when opening a file.
    if written_path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
        name.trim_end_matches([' ', '.']).to_ascii_lowercase().ends_with(".vm.at")
    }) {
        return Err(format!(
            "`{written}` is a desktop-only .vm.at adapter and cannot supply a Web port"
        ));
    }
    for dir in [root.to_path_buf(), root.join("src").join("front")] {
        let plain = dir.join(written_path);
        // The Web adapter wins over the stable port name; `.vm.at` is desktop.
        if let Some(stem) = written.strip_suffix(".at") {
            let adapter = dir.join(format!("{stem}.web.at"));
            if adapter.is_file() {
                return Ok(adapter);
            }
        }
        if plain.is_file() {
            return Ok(plain);
        }
    }
    let adapter = if written.ends_with(".at") {
        " or its `.web.at` adapter"
    } else {
        ""
    };
    Err(format!(
        "no Web source for `{written}`{adapter} in the project"
    ))
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The signature of one Web export, as far as the checked call can carry it.
#[derive(Debug, PartialEq)]
pub struct TsExport {
    pub params: Vec<(String, AgeWebType)>,
    pub result: AgeWebType,
    pub asynchronous: bool,
}

/// A return type: `T`, or `Promise<T>` for an export the caller must `.wait`.
#[derive(Debug, PartialEq)]
enum TsReturn {
    Plain(AgeWebType),
    Promise(AgeWebType),
}

/// Read `export [async] function <name>(…)[: T]` and
/// `export const <name>[: (…) => T] = [async] (…)[: T] =>` from a Web module.
/// Anything a checked call cannot carry (optional or rest parameters, other
/// types, a missing annotation) is an error naming the cause.
pub fn parse_ts_export(text: &str, name: &str) -> Result<TsExport, String> {
    let cleaned = strip_comments_and_strings(text);
    let mut rest = cleaned.as_str();
    while let Some(at) = find_word(rest, "export") {
        let (before, after) = rest.split_at(at);
        rest = &after["export".len()..];
        // A module declaration can follow a line terminator without an
        // explicit semicolon. Keep checking the previous token on the same
        // line so an identifier or a property named export is not a binding.
        let preceding = before.trim_end();
        let opens_statement = preceding.is_empty()
            || preceding.ends_with([';', '{', '}'])
            || before[preceding.len()..].contains(['\n', '\r', '\u{2028}', '\u{2029}']);
        if !opens_statement {
            continue;
        }
        let after = rest.trim_start();
        // The component emits a named import. A function's local name in
        // an export default declaration is not a named module export.
        if word(after).0 == "default" {
            continue;
        }
        let (asynchronous, after) = match after.strip_prefix("async") {
            Some(tail) if tail.starts_with(char::is_whitespace) => (true, tail.trim_start()),
            _ => (false, after),
        };
        let statement = match word(after) {
            ("function", tail) => Some(parse_function(tail, asynchronous)),
            ("const" | "let", tail) if !asynchronous => Some(parse_const(tail)),
            _ => None,
        };
        let Some(statement) = statement else { continue };
        // A malformed export only speaks for the name it still declares.
        match statement {
            Ok((declared, export)) if declared == name => return Ok(export),
            Err(reason) if statement_name(after) == Some(name) => return Err(reason),
            // Another export of the same module: keep reading.
            _ => rest = after,
        }
    }
    if cleaned.contains("export {") || cleaned.contains("export *") {
        return Err(format!(
            "`{name}` is re-exported; import it from the module that declares it"
        ));
    }
    Err(format!("`{name}` is not exported by this module"))
}

/// The identifier a malformed `function`/`const` export still clearly names.
fn statement_name(after: &str) -> Option<&str> {
    let (_, tail) = word(after);
    let (declared, _) = word(tail.trim_start());
    (!declared.is_empty() && is_ident(declared.chars().next().expect("non-empty")))
        .then_some(declared)
}

fn parse_function(tail: &str, asynchronous: bool) -> Result<(&str, TsExport), String> {
    let (declared, tail) = word(tail.trim_start());
    let (params, tail) = parenthesized(tail.trim_start())?;
    let params = parse_params(params)?;
    let result = parse_return(tail.trim_start())?;
    let (result, asynchronous) = resolved_return(asynchronous, result)?;
    Ok((
        declared,
        TsExport {
            params,
            result,
            asynchronous,
        },
    ))
}

fn parse_const(tail: &str) -> Result<(&str, TsExport), String> {
    let (declared, tail) = word(tail.trim_start());
    let tail = tail.trim_start();
    // `const f: (…) => T = …` states the type before the initializer;
    // `const f = [async] (…)[: T] => …` carries it on the arrow.
    let annotated = match tail.strip_prefix(':') {
        Some(rest) => {
            let (params, rest) = parenthesized(rest.trim_start())?;
            let rest = rest
                .trim_start()
                .strip_prefix("=>")
                .ok_or("the declared export type has no `=>`")?;
            let (result, rest) = parse_type(rest.trim_start())?;
            Some((params, result, rest.trim_start()))
        }
        None => None,
    };
    let initializer = annotated
        .as_ref()
        .map_or(tail, |(_, _, rest)| *rest)
        .strip_prefix('=')
        .filter(|rest| !rest.starts_with(['>', '=']))
        .ok_or("the export has no function initializer")?;
    let initializer = initializer.trim_start();
    let (asynchronous, initializer) = match word(initializer) {
        ("async", tail) => (true, tail.trim_start()),
        _ => (false, initializer),
    };
    // The initializer must be a function; its body is the export's business.
    let (initializer_params, rest) = parenthesized(initializer)?;
    let (params, result, asynchronous) = match annotated {
        // The annotation is the contract.
        Some((params, result, _)) => {
            let (result, asynchronous) = resolved_return(asynchronous, Some(result))?;
            (parse_params(params)?, result, asynchronous)
        }
        None => {
            let result = parse_return(rest.trim_start())?;
            let (result, asynchronous) = resolved_return(asynchronous, result)?;
            (parse_params(initializer_params)?, result, asynchronous)
        }
    };
    Ok((
        declared,
        TsExport {
            params,
            result,
            asynchronous,
        },
    ))
}

/// `async` names a Promise; a plain function may return either.
fn resolved_return(
    asynchronous: bool,
    result: Option<TsReturn>,
) -> Result<(AgeWebType, bool), String> {
    match (asynchronous, result) {
        (_, Some(TsReturn::Promise(result))) => Ok((result, true)),
        (true, _) => Err("an `async` export must return `Promise<T>`".to_string()),
        (false, Some(TsReturn::Plain(result))) => Ok((result, false)),
        (false, None) => Err("the export has no return type annotation".to_string()),
    }
}

/// The `: T` after a parameter list, up to the body.
fn parse_return(rest: &str) -> Result<Option<TsReturn>, String> {
    match rest.strip_prefix(':') {
        Some(rest) => parse_type(rest.trim_start()).map(|(result, _)| Some(result)),
        None => Ok(None),
    }
}

/// One type: `string`, `boolean`, `number` or a `Promise` of one of them.
fn parse_type(rest: &str) -> Result<(TsReturn, &str), String> {
    let (text, rest) = type_text(rest);
    let text = text.trim();
    if let Some(inner) = text
        .strip_prefix("Promise<")
        .and_then(|inner| inner.strip_suffix('>'))
    {
        return map_type(inner.trim()).map(|result| (TsReturn::Promise(result), rest));
    }
    map_type(text).map(|result| (TsReturn::Plain(result), rest))
}

fn map_type(text: &str) -> Result<AgeWebType, String> {
    match text {
        "string" => Ok(AgeWebType::Str),
        "boolean" => Ok(AgeWebType::Bool),
        "number" => Ok(AgeWebType::Int),
        other => Err(format!(
            "type `{other}` is not one of string, boolean or number"
        )),
    }
}

fn parse_params(params: &str) -> Result<Vec<(String, AgeWebType)>, String> {
    if params.trim().is_empty() {
        return Ok(Vec::new());
    }
    split_top_level(params)
        .into_iter()
        // A trailing comma (common in multi-line signatures) is not a parameter.
        .filter(|param| !param.trim().is_empty())
        .map(|param| parse_param(param.trim()))
        .collect()
}

fn parse_param(param: &str) -> Result<(String, AgeWebType), String> {
    let unsupported = |kind: &str| {
        Err(format!(
            "{kind} parameters are not supported by checked Web calls"
        ))
    };
    if param.starts_with("...") {
        return unsupported("rest");
    }
    if param.starts_with(['{', '[']) {
        return unsupported("destructuring");
    }
    let (name, rest) = word(param);
    let rest = rest.trim_start();
    if rest.starts_with('?') {
        return Err(format!(
            "parameter `{name}` is optional; a checked call always passes every argument"
        ));
    }
    let rest = rest
        .strip_prefix(':')
        .ok_or_else(|| format!("parameter `{name}` has no type annotation"))?;
    match parse_type(rest.trim_start())?.0 {
        TsReturn::Plain(ty) => Ok((name.to_string(), ty)),
        TsReturn::Promise(_) => Err(format!("parameter `{name}` takes a Promise")),
    }
}

/// The leading identifier and what follows it.
fn word(text: &str) -> (&str, &str) {
    let end = text
        .char_indices()
        .find(|(_, c)| !is_ident(*c))
        .map_or(text.len(), |(index, _)| index);
    (&text[..end], &text[end..])
}

/// The offset of `needle` in `text` as a whole word.
fn find_word(text: &str, needle: &str) -> Option<usize> {
    text.match_indices(needle).find_map(|(index, _)| {
        let before = text[..index].chars().last();
        let after = text[index + needle.len()..].chars().next();
        (before.is_none_or(|c| !is_ident(c)) && after.is_none_or(|c| !is_ident(c))).then_some(index)
    })
}

/// `(inner)rest` of a parenthesized group.
fn parenthesized(text: &str) -> Result<(&str, &str), String> {
    if !text.starts_with('(') {
        return Err("the export has no parameter list".to_string());
    }
    let end = top_level(&text[1..])
        .find(|(index, c)| *c == ')')
        .map_or(text.len(), |(index, _)| index + 1);
    Ok((&text[1..end], &text[(end + 1).min(text.len())..]))
}

/// A type ends at the first top-level `=`, `;`, `{` or `)`.
fn type_text(text: &str) -> (&str, &str) {
    let end = top_level(text)
        .find(|(_, c)| matches!(c, '=' | ';' | '{' | ')' | ','))
        .map_or(text.len(), |(index, _)| index);
    (&text[..end], &text[end..])
}

fn split_top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    for (index, c) in top_level(text) {
        if c == ',' {
            parts.push(&text[start..index]);
            start = index + 1;
        }
    }
    parts.push(&text[start..]);
    parts
}

/// `(byte index, char)` of every character outside `()`, `[]`, `{}` and `<>`.
fn top_level(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut depth = 0i32;
    text.char_indices().filter(move |(_, c)| {
        let at_level = depth == 0;
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth = (depth - 1).max(0),
            _ => {}
        }
        at_level && !matches!(c, '<' | '>')
    })
}

/// Blank comments and string bodies (newlines and quotes stay), so the export
/// scan never reads a word out of either.
fn strip_comments_and_strings(text: &str) -> String {
    let mut out = text.to_string().into_bytes();
    let bytes = &mut out;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    bytes[index] = b' ';
                    index += 1;
                }
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                let end = text[index..]
                    .find("*/")
                    .map_or(bytes.len(), |at| index + at + 2);
                while index < end {
                    if bytes[index] != b'\n' {
                        bytes[index] = b' ';
                    }
                    index += 1;
                }
            }
            quote @ (b'"' | b'\'' | b'`') => {
                index += 1;
                while index < bytes.len() && bytes[index] != quote {
                    match bytes[index] {
                        b'\\' => {
                            bytes[index] = b' ';
                            index += 1;
                            if index < bytes.len() {
                                bytes[index] = b' ';
                                index += 1;
                            }
                        }
                        b'\n' => index += 1,
                        _ => {
                            bytes[index] = b' ';
                            index += 1;
                        }
                    }
                }
                index += 1;
            }
            _ => index += 1,
        }
    }
    String::from_utf8(out).expect("blanking keeps the text UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export(text: &str, name: &str) -> Result<TsExport, String> {
        parse_ts_export(text, name)
    }

    const HOST: &str = r#"
// picks files; `//` in a string is not a comment: "https://example//x"
import { choose } from './choose';
export const label = 'export function decoy(a: string): string';
export function pickLocalFiles(): Promise<string> { return choose('book'); }
export async function transferLocalFile(
    local_id: string,
    kind: string, // trailing comment
): Promise<string> { return kind + local_id; }
export function enabled(): boolean { return true; }
export const count = (kind: string, all: boolean): number => all ? kind.length : 0;
export const mounted: (pdf: string) => Promise<string> = async (pdf) => pdf;
export function plain(text: string): string { return text; }
export function optional(text?: string): string { return text ?? ''; }
export function untyped(text): string { return text; }
export function wide(text: string[] | null): string { return ''; }
export function bare(text: string) { return text; }
// The Reader engine host: a multi-line signature with a trailing comma.
export async function mountProductEngine(
    sessionId: string,
    bookId: string,
    sourceHash: string,
): Promise<string> { return 'ok'; }
"#;

    #[test]
    fn reads_the_shapes_a_checked_call_carries() {
        let str_ = AgeWebType::Str;
        assert_eq!(
            export(HOST, "pickLocalFiles"),
            Ok(TsExport {
                params: vec![],
                result: str_,
                asynchronous: true
            })
        );
        assert_eq!(
            export(HOST, "transferLocalFile"),
            Ok(TsExport {
                params: vec![("local_id".into(), str_), ("kind".into(), str_)],
                result: str_,
                asynchronous: true,
            })
        );
        assert_eq!(
            export(HOST, "enabled"),
            Ok(TsExport {
                params: vec![],
                result: AgeWebType::Bool,
                asynchronous: false
            })
        );
        assert_eq!(
            export(HOST, "count"),
            Ok(TsExport {
                params: vec![("kind".into(), str_), ("all".into(), AgeWebType::Bool)],
                result: AgeWebType::Int,
                asynchronous: false,
            })
        );
        assert_eq!(
            export(HOST, "mounted"),
            Ok(TsExport {
                params: vec![("pdf".into(), str_)],
                result: str_,
                asynchronous: true
            })
        );
        assert_eq!(
            export(HOST, "plain"),
            Ok(TsExport {
                params: vec![("text".into(), str_)],
                result: str_,
                asynchronous: false
            })
        );
        let engine = ("sessionId".to_string(), str_);
        assert_eq!(
            export(HOST, "mountProductEngine"),
            Ok(TsExport {
                params: vec![engine, ("bookId".into(), str_), ("sourceHash".into(), str_),],
                result: str_,
                asynchronous: true,
            })
        );
    }

    #[test]
    fn names_what_a_checked_call_cannot_carry() {
        assert_eq!(
            export(HOST, "optional").unwrap_err(),
            "parameter `text` is optional; a checked call always passes every argument"
        );
        assert_eq!(
            export(HOST, "untyped").unwrap_err(),
            "parameter `text` has no type annotation"
        );
        assert_eq!(
            export(HOST, "wide").unwrap_err(),
            "type `string[] | null` is not one of string, boolean or number"
        );
        assert_eq!(
            export(HOST, "bare").unwrap_err(),
            "the export has no return type annotation"
        );
        assert_eq!(
            export(HOST, "missing").unwrap_err(),
            "`missing` is not exported by this module"
        );
        assert_eq!(
            export(
                "export { pickLocalFiles } from './other';",
                "pickLocalFiles"
            )
            .unwrap_err(),
            "`pickLocalFiles` is re-exported; import it from the module that declares it"
        );
    }

    #[test]
    fn scans_only_function_imports() {
        let source = "use.web pick, move from \"src/front/ports/file_host.at\"\n\
            use.web component Card from \"src/front/Card.vue\"\n\
            use.web composable useT from \"./i18n.ts\"\n\
            use.webfn broken from \"x.ts\"\n\
            // use.web commented from \"x.ts\"\n";
        assert_eq!(
            scan_web_fn_imports(source),
            vec![WebFnImport {
                syms: vec!["pick".into(), "move".into()],
                path: "src/front/ports/file_host.at".into(),
            }]
        );
        assert!(scan_web_fn_imports("widget App { view { text \"use.web\" } }").is_empty());
    }
}
