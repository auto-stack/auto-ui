//! Bind declared backend functions to the checked widget HTTP lane.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};

use ace_core::source::packages::PackageModuleInput;
use auto_api_contract::{
    ApiContract, ApiExtractor, ApiType, EndpointContract, ParamSource, ResponseKind,
};

pub(super) const PACKAGE: &str = "back";
pub(super) const MODULE: &str = "api";
pub(super) const SCOPED_URL: &str = "auto:back:";
pub(super) const APP_URL: &str = "auto:app:";

#[derive(Clone, Copy)]
pub(super) enum BackendTarget {
    Scoped,
    App,
}

impl BackendTarget {
    fn prefix(self) -> &'static str {
        match self {
            Self::Scoped => SCOPED_URL,
            Self::App => APP_URL,
        }
    }
}

/// PLAN-1174 (V-01): project bare `var <field> = []` store model fields whose
/// assignments uniquely match a checked `GET <path> -> []Record` endpoint in
/// `src/back/api.at` (017-chat `contacts`/`messages`, 018-book-reader `books`).
///
/// Any field with zero matching endpoints, an unknown/ambiguous path, or
/// conflicting record types across assignments is left untouched as bare `[]`
/// so the checked front door rejects it by name.
pub(super) fn project_store_http_lists(app_at: &Path, units: &mut [PackageModuleInput]) {
    let Some(path) = app_at
        .ancestors()
        .skip(1)
        .take(3)
        .find_map(auto_ace_config::config::resolve_back_api)
    else {
        return;
    };
    let Ok(source) = crate::ui::ace_package_bridge::cache::read_watched_string(&path) else {
        return;
    };
    let Ok(api) = ApiExtractor::new().extract_from_source(MODULE, source.as_str()) else {
        return;
    };
    let contract = ApiContract::build(&api);

    // Map unique 0-arg GET paths -> (fn_name, record_name) when returning `[]Record`.
    // Ambiguous paths (>1 matching endpoint) map to `None`.
    let mut by_path: BTreeMap<String, Option<(String, String)>> = BTreeMap::new();
    for endpoint in &contract.endpoints {
        if endpoint.method != "GET"
            || endpoint.response != ResponseKind::Json
            || !endpoint.params.is_empty()
            || !identifier(&endpoint.fn_name)
        {
            continue;
        }
        let trimmed = endpoint.response_decl.trim();
        let response_decl = trimmed
            .strip_prefix('~')
            .map(str::trim)
            .or_else(|| {
                trimmed
                    .strip_prefix("Future<")
                    .and_then(|rest| rest.strip_suffix('>'))
                    .map(str::trim)
            })
            .unwrap_or(trimmed);
        let Some(JsonType::List(inner)) = JsonType::parse(response_decl, &api.types) else {
            continue;
        };
        let JsonType::Record(record) = inner.as_ref() else {
            continue;
        };
        if record_fields(&api.types, record).is_err() {
            continue;
        }
        let key = endpoint.path.trim().to_string();
        by_path
            .entry(key)
            .and_modify(|slot| *slot = None)
            .or_insert_with(|| Some((endpoint.fn_name.clone(), record.clone())));
    }
    let unique_endpoints: BTreeMap<String, (String, String)> = by_path
        .into_iter()
        .filter_map(|(path, pair)| pair.map(|p| (path, p)))
        .collect();
    if unique_endpoints.is_empty() {
        return;
    }

    // Track (store_unit_id, store_name, added_back_api_items) so consumer units
    // that import the store also receive the `use back.api:` symbols.
    let mut propagated: Vec<(String, String, Vec<String>)> = Vec::new();

    for unit in units.iter_mut() {
        if unit.package == PACKAGE || unit.source.contains("widget ") {
            continue;
        }
        let store_name = unit.source.lines().find_map(|line| {
            let rest = line.trim_start().strip_prefix("store ")?;
            let name = rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next()?;
            identifier(name).then(|| name.to_string())
        });
        let Some(store_name) = store_name else {
            continue;
        };
        let mut bare_fields: Vec<String> = Vec::new();
        let mut in_model = false;
        let mut model_depth = 0usize;
        for line in unit.source.lines() {
            let t = line.trim();
            if !in_model {
                if t.starts_with("model") && t.contains('{') {
                    in_model = true;
                    model_depth = t.matches('{').count().saturating_sub(t.matches('}').count());
                }
                continue;
            }
            if let Some(rest) = t.strip_prefix("var ") {
                if let Some((name, init)) = rest.split_once('=') {
                    let name = name.trim();
                    let init = init.split("//").next().unwrap_or(init).trim();
                    if identifier(name) && init == "[]" {
                        bare_fields.push(name.to_string());
                    }
                }
            }
            model_depth = model_depth + t.matches('{').count();
            model_depth = model_depth.saturating_sub(t.matches('}').count());
            if model_depth == 0 {
                break;
            }
        }
        if bare_fields.is_empty() {
            continue;
        }

        // Verify each bare field has a unique record type across all assignments.
        let mut field_plans: Vec<(String, String, Vec<(String, String)>)> = Vec::new();
        for field in &bare_fields {
            let assign_prefix = format!(".{field} = ");
            let mut record: Option<String> = None;
            let mut rewrites: Vec<(String, String)> = Vec::new();
            let mut valid = true;
            let mut saw_any = false;
            for line in unit.source.lines() {
                let code = line.split("//").next().unwrap_or(line).trim();
                let Some(rhs) = code.strip_prefix(&assign_prefix) else {
                    continue;
                };
                saw_any = true;
                let rhs = rhs.trim();
                let Some(arg) = rhs
                    .strip_prefix("Http.get_json(\"")
                    .and_then(|s| s.strip_suffix("\")"))
                else {
                    valid = false;
                    break;
                };
                let Some((fn_name, rec_name)) = unique_endpoints.get(arg) else {
                    valid = false;
                    break;
                };
                match &record {
                    None => record = Some(rec_name.clone()),
                    Some(prev) if prev == rec_name => {}
                    Some(_) => {
                        valid = false;
                        break;
                    }
                }
                let pair = (arg.to_string(), fn_name.clone());
                if !rewrites.contains(&pair) {
                    rewrites.push(pair);
                }
            }
            if valid && saw_any {
                if let Some(rec_name) = record {
                    field_plans.push((field.clone(), rec_name, rewrites));
                }
            }
        }
        if field_plans.is_empty() {
            continue;
        }

        let mut added_items: Vec<String> = Vec::new();
        let mut out = String::with_capacity(unit.source.len() + 128);
        for line in unit.source.split_inclusive('\n') {
            let trimmed_end = line.trim_end_matches(['\n', '\r']);
            let nl = &line[trimmed_end.len()..];
            let indent = &trimmed_end[..trimmed_end.len() - trimmed_end.trim_start().len()];
            let t = trimmed_end.trim();
            let mut replaced = None;
            for (field, rec_name, rewrites) in &field_plans {
                if let Some(rest) = t.strip_prefix(&format!("var {field}")) {
                    let after_name = rest.trim_start();
                    if let Some(after_eq) = after_name.strip_prefix('=') {
                        let code = after_eq.split("//").next().unwrap_or(after_eq).trim();
                        if code == "[]" {
                            replaced = Some(format!("{indent}var {field} List<{rec_name}> = []{nl}"));
                            if !added_items.contains(rec_name) {
                                added_items.push(rec_name.clone());
                            }
                            break;
                        }
                    }
                }
                for (url, fn_name) in rewrites {
                    let needle = format!(".{field} = Http.get_json(\"{url}\")");
                    if t == needle {
                        replaced = Some(format!("{indent}.{field} = {fn_name}().wait{nl}"));
                        if !added_items.contains(fn_name) {
                            added_items.push(fn_name.clone());
                        }
                        break;
                    }
                }
                if replaced.is_some() {
                    break;
                }
            }
            match replaced {
                Some(line) => out.push_str(&line),
                None => out.push_str(line),
            }
        }
        unit.source = add_back_api_imports(&out, &added_items);
        propagated.push((unit.id.clone(), store_name, added_items));
    }

    if propagated.is_empty() {
        return;
    }
    for unit in units.iter_mut() {
        if unit.package == PACKAGE {
            continue;
        }
        let mut to_add: Vec<String> = Vec::new();
        for (store_id, store_name, items) in &propagated {
            if unit.id == *store_id {
                continue;
            }
            let imports_store = unit.source.lines().any(|line| {
                let Some(rest) = line.trim_start().strip_prefix("use ") else {
                    return false;
                };
                let Some((module, syms)) = rest.split_once(':') else {
                    return false;
                };
                let module = module.trim();
                (module == store_id || module == "store" || module.ends_with(&format!(".{store_id}")))
                    && syms.split(',').any(|s| s.trim() == store_name)
            });
            if imports_store {
                for item in items {
                    if !to_add.contains(item) {
                        to_add.push(item.clone());
                    }
                }
            }
        }
        if !to_add.is_empty() {
            unit.source = add_back_api_imports(&unit.source, &to_add);
        }
    }
}

fn add_back_api_imports(src: &str, items: &[String]) -> String {
    if items.is_empty() {
        return src.to_string();
    }
    let prefix = format!("use {PACKAGE}.{MODULE}: ");
    let mut lines: Vec<String> = src.split_inclusive('\n').map(str::to_string).collect();
    if let Some(pos) = lines
        .iter()
        .position(|line| line.trim_start().starts_with(&prefix))
    {
        let existing = lines[pos].trim_end_matches(['\r', '\n']);
        let nl = &lines[pos][existing.len()..];
        let mut list: Vec<String> = existing
            .split_once(':')
            .map(|(_, rhs)| {
                rhs.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        for item in items {
            if !list.contains(item) {
                list.push(item.clone());
            }
        }
        lines[pos] = format!("{prefix}{}{nl}", list.join(", "));
        return lines.concat();
    }
    let mut out = format!("{prefix}{}\n", items.join(", "));
    out.push_str(src);
    out
}

fn ident_used_outside_span(source: &str, name: &str, skip_start: usize, skip_end: usize) -> bool {
    if name.is_empty() {
        return false;
    }
    let bytes = source.as_bytes();
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut from = 0usize;
    while let Some(rel) = source[from..].find(name) {
        let pos = from + rel;
        let end = pos + name.len();
        from = pos + 1;
        if pos >= skip_start && pos < skip_end {
            continue;
        }
        let left_ok = pos == 0 || !is_ident(bytes[pos - 1]);
        let right_ok = end == bytes.len() || !is_ident(bytes[end]);
        if left_ok && right_ok {
            return true;
        }
    }
    false
}

pub(super) fn append_contract(
    app_at: &Path,
    units: &mut Vec<PackageModuleInput>,
    target: BackendTarget,
) -> Result<Option<PathBuf>, String> {
    let mut names = BTreeSet::new();
    let mut module_aliases: Vec<(String, String)> = Vec::new();
    for unit in units.iter() {
        if unit.source.contains("back.api") {
            let key = format!("{}::{}", unit.package, unit.id);
            if let Ok(tree) = ace_core::source::item_tree::scan_module_item_tree(&key, &unit.source) {
                for u in &tree.uses {
                    match u.module_path.as_slice() {
                        [package, module] if package == PACKAGE && module == MODULE => {
                            if u.symbols.is_empty() {
                                let alias = u.alias.as_deref().unwrap_or(MODULE).to_string();
                                module_aliases.push((alias, unit.source.clone()));
                            } else {
                                for sym in &u.symbols {
                                    if u.is_pub || ident_used_outside_span(&unit.source, sym, u.span.start, u.span.end) {
                                        names.insert(sym.clone());
                                    }
                                }
                            }
                        }
                        [package, module, name] if package == PACKAGE && module == MODULE => {
                            let bound = u.alias.as_deref().unwrap_or(name.as_str());
                            if u.is_pub || ident_used_outside_span(&unit.source, bound, u.span.start, u.span.end) {
                                names.insert(name.clone());
                            }
                        }
                        _ => {}
                    }
                }
                continue;
            }
            // Fallback to full route admission only if skeleton scanning fails.
            let Ok(syntax) = super::ace_route::route_syntax(unit, units) else {
                continue;
            };
            for import in syntax.imports {
                match import.path.as_slice() {
                    [package, module, name] => {
                        if package == PACKAGE
                            && module == MODULE
                            && (import.reexport || syntax.referenced.contains(import.bound_name()))
                        {
                            names.insert(name.clone());
                        }
                    }
                    [package, module] => {
                        if package == PACKAGE && module == MODULE {
                            module_aliases.push((import.bound_name().to_string(), unit.source.clone()));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if names.is_empty() && module_aliases.is_empty() {
        return Ok(None);
    }
    let path = app_at
        .ancestors()
        .skip(1)
        .take(3)
        .find_map(auto_ace_config::config::resolve_back_api)
        .ok_or_else(|| "source.age.back-api: missing back/api.at".to_string())?;
    let error = |message: String| format!("source.age.back-api: {}: {message}", path.display());
    let source = crate::ui::ace_package_bridge::cache::read_watched_string(&path)
        .map_err(|err| error(err.to_string()))?;
    let api = ApiExtractor::new()
        .extract_from_source(MODULE, source.as_str())
        .map_err(error)?;
    let contract = ApiContract::build(&api);
    if !module_aliases.is_empty() {
        for endpoint in &contract.endpoints {
            let referenced = module_aliases.iter().any(|(alias, src)| {
                let call = format!("{alias}.{}(", endpoint.fn_name);
                let spaced = format!("{alias}.{} ", endpoint.fn_name);
                src.contains(&call) || src.contains(&spaced)
            });
            if referenced {
                names.insert(endpoint.fn_name.clone());
            }
        }
        if names.is_empty() {
            return Ok(None);
        }
    }
    let mut bindings = String::new();
    let mut records = BTreeSet::new();
    for name in names {
        if api.types.iter().any(|record| record.name == name) {
            records.insert(name);
            continue;
        }
        let mut matches = contract
            .endpoints
            .iter()
            .filter(|endpoint| endpoint.fn_name == name);
        let endpoint = matches
            .next()
            .ok_or_else(|| error(format!("undeclared endpoint `{name}`")))?;
        if matches.next().is_some() {
            return Err(error(format!("ambiguous endpoint `{name}`")));
        }
        if api
            .endpoints
            .iter()
            .filter(|decl| decl.fn_name == name)
            .any(|decl| decl.params.iter().any(|param| param.default.is_some()))
        {
            return Err(error(format!("unsupported checked signature for `{name}`")));
        }
        write_binding(&mut bindings, endpoint, &api.types, &mut records, target).map_err(&error)?;
    }
    let written = write_records(&mut bindings, &api.types, records).map_err(&error)?;
    let shapes = backend_record_shapes(&api.types, &written).map_err(&error)?;
    share_record_declarations(units, &shapes);
    units.push(PackageModuleInput {
        package: PACKAGE.into(),
        version: "1.0.0".into(),
        id: MODULE.into(),
        source: bindings,
        provider: None,
    });
    Ok(Some(path))
}

fn identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[derive(Clone)]
enum JsonType {
    Int,
    /// PLAN-1134（T-03，F1134-01）：JSON 数字面。025 的 `Snapshot` 用
    /// `cpu float` / `cores []float`，此前整个端点被拒。
    Float,
    Bool,
    Text,
    Record(String),
    List(Box<JsonType>),
    Optional(Box<JsonType>),
}

impl JsonType {
    fn parse(ty: &str, records: &[ApiType]) -> Option<Self> {
        let ty = ty.trim();
        Some(match ty {
            "int" | "i32" => Self::Int,
            "float" | "f32" => Self::Float,
            "bool" => Self::Bool,
            "str" | "Str" | "String" => Self::Text,
            name if identifier(name) && records.iter().any(|record| record.name == name) => {
                Self::Record(name.into())
            }
            _ => {
                if let Some(inner) = ty.strip_prefix('?') {
                    Self::Optional(Box::new(Self::parse(inner, records)?))
                } else {
                    let inner = ty
                        .strip_prefix("[]")
                        .or_else(|| ty.strip_prefix("List<")?.strip_suffix('>'))?;
                    Self::List(Box::new(Self::parse(inner, records)?))
                }
            }
        })
    }

    fn spelling(&self) -> String {
        match self {
            Self::Int => "int".into(),
            Self::Float => "f32".into(),
            Self::Bool => "bool".into(),
            Self::Text => "Str".into(),
            Self::Record(name) => name.clone(),
            Self::List(inner) => format!("List<{}>", inner.spelling()),
            Self::Optional(inner) => format!("?{}", inner.spelling()),
        }
    }

    fn record_names(&self, names: &mut BTreeSet<String>) {
        match self {
            Self::Record(name) => {
                names.insert(name.clone());
            }
            Self::List(inner) | Self::Optional(inner) => inner.record_names(names),
            _ => {}
        }
    }
}

fn record_fields<'a>(
    records: &'a [ApiType],
    name: &str,
) -> Result<Vec<(&'a str, JsonType)>, String> {
    let mut matching = records.iter().filter(|record| record.name == name);
    let record = matching
        .next()
        .ok_or_else(|| format!("undeclared backend record `{name}`"))?;
    if matching.next().is_some() || record.alias_of.is_some() || record.fields.is_empty() {
        return Err(format!("unsupported checked backend record `{name}`"));
    }
    record
        .fields
        .iter()
        .map(|field| {
            let ty = JsonType::parse(&field.ty, records)
                .filter(|ty| !matches!(ty, JsonType::Optional(_)));
            match ty {
                Some(ty)
                    if identifier(&field.name) && !field.optional && field.default.is_none() =>
                {
                    Ok((field.name.as_str(), ty))
                }
                _ => Err(format!(
                    "unsupported checked backend field `{name}.{}`",
                    field.name
                )),
            }
        })
        .collect()
}

/// PLAN-1134（T-03）：请求体的记录必须是**有限**的——递归/自引用记录在请求
/// 侧无法安全物化成 JSON 形参（响应侧 `JsonDecoder` 同判，本节在生成前拒绝）。
fn request_record_is_finite(
    records: &[ApiType],
    name: &str,
    stack: &mut Vec<String>,
) -> Result<(), String> {
    if stack.iter().any(|seen| seen == name) {
        return Err(format!("recursive checked backend record `{name}`"));
    }
    stack.push(name.to_string());
    for (_, ty) in record_fields(records, name)? {
        if let JsonType::Record(inner) = ty {
            request_record_is_finite(records, &inner, stack)?;
        }
    }
    stack.pop();
    Ok(())
}

fn write_records(
    source: &mut String,
    records: &[ApiType],
    mut pending: BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
    let mut written = BTreeSet::new();
    while let Some(name) = pending.pop_first() {
        if !written.insert(name.clone()) {
            continue;
        }
        writeln!(source, "pub type {name} {{").unwrap();
        for (field, ty) in record_fields(records, &name)? {
            writeln!(source, "    {field} {}", ty.spelling()).unwrap();
            ty.record_names(&mut pending);
        }
        writeln!(source, "}}").unwrap();
    }
    Ok(written)
}

/// PLAN-1146（015）：记录类型的**同一性**。消费单元各自带着一份 `type Note { … }`
/// 副本时，`.notes = list_notes()` 两侧是两个同名异身的记录（`expected list,
/// found list`）。后端单元已经导出同名记录：已经从 `back.api` 导入其它名字、且
/// 自己的副本与后端记录**逐字段同构**（字段名同序；类型只差 `str`/`Str`、
/// `[]T`/`List<T>` 这类同义拼写）的单元改为导入它，并去掉副本。不同构的副本、
/// 没有导入后端的单元都不动。
fn share_record_declarations(
    units: &mut [PackageModuleInput],
    shapes: &BTreeMap<String, Vec<(String, String)>>,
) {
    let prefix = format!("use {PACKAGE}.{MODULE}: ");
    for unit in units.iter_mut() {
        if unit.package == PACKAGE {
            continue;
        }
        let mut lines: Vec<String> = unit
            .source
            .split_inclusive('\n')
            .map(str::to_string)
            .collect();
        let Some(import_at) = lines.iter().position(|line| line.starts_with(&prefix)) else {
            continue;
        };
        fn bare(line: &str) -> &str {
            line.trim_end_matches(['\r', '\n']).trim_end()
        }
        // PLAN-1134（025 实证）：单元已经**从别的模块**导入同名类型时不动它——
        // 否则"删掉本地副本 + 加进 back.api 导入"会与该 `use` 构成
        // `source.module-duplicate-import`（025 的 `DiskInfo`：`types` 与
        // `back.api` 两侧同名记录）。
        let imported_elsewhere: Vec<String> = lines
            .iter()
            .filter(|line| line.trim_start().starts_with("use ") && !line.starts_with(&prefix))
            .flat_map(|line| {
                line.trim()
                    .split_once(':')
                    .map(|(_, list)| {
                        list.split(',')
                            .map(|name| name.trim().to_string())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let mut shared: Vec<String> = Vec::new();
        for (record, shape) in shapes {
            if imported_elsewhere.iter().any(|name| name == record) {
                continue;
            }
            let Some(start) = lines
                .iter()
                .position(|line| bare(line) == format!("type {record} {{"))
            else {
                continue;
            };
            let Some(end) = (start + 1..lines.len()).find(|&k| bare(&lines[k]) == "}") else {
                continue;
            };
            if declared_shape(&lines[start + 1..end]) != *shape {
                continue;
            }
            lines.drain(start..=end);
            shared.push(record.clone());
        }
        if shared.is_empty() {
            continue;
        }
        let import = lines[import_at].clone();
        let tail = if import.ends_with('\n') { "\n" } else { "" };
        let mut names: Vec<String> = import[prefix.len()..]
            .trim_end_matches(['\r', '\n'])
            .split(',')
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .collect();
        for record in shared {
            if !names.contains(&record) {
                names.push(record);
            }
        }
        lines[import_at] = format!("{prefix}{}{tail}", names.join(", "));
        unit.source = lines.concat();
    }
}

/// `type R { … }` 体内的 `(字段名, 归一化类型)` 序列；注释与空行不计。
fn declared_shape(body: &[String]) -> Vec<(String, String)> {
    body.iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let name = parts.next()?;
            let ty = parts.next().unwrap_or("");
            Some((name.to_string(), normalize_declared_type(ty)))
        })
        .collect()
}

/// 声明文本的类型名归一：`str`/`Str`/`String` → `str`，`int`/`i32` → `int`，
/// `float`/`f32`/`f64` → `float`，`[]T`/`List<T>` → `list<T>`，`?T` → `opt<T>`；
/// 其余原样。
fn normalize_declared_type(ty: &str) -> String {
    let ty = ty.trim();
    if let Some(inner) = ty.strip_prefix('?') {
        return format!("opt<{}>", normalize_declared_type(inner));
    }
    if let Some(inner) = ty.strip_prefix("[]") {
        return format!("list<{}>", normalize_declared_type(inner));
    }
    if let Some(inner) = ty
        .strip_prefix("List<")
        .and_then(|rest| rest.strip_suffix('>'))
    {
        return format!("list<{}>", normalize_declared_type(inner));
    }
    match ty {
        "str" | "Str" | "String" => "str".to_string(),
        "int" | "i32" => "int".to_string(),
        "float" | "f32" | "f64" => "float".to_string(),
        other => other.to_string(),
    }
}

fn normalize_json_type(ty: &JsonType) -> String {
    match ty {
        JsonType::Int => "int".to_string(),
        JsonType::Float => "float".to_string(),
        JsonType::Bool => "bool".to_string(),
        JsonType::Text => "str".to_string(),
        JsonType::Record(name) => name.clone(),
        JsonType::List(inner) => format!("list<{}>", normalize_json_type(inner)),
        JsonType::Optional(inner) => format!("opt<{}>", normalize_json_type(inner)),
    }
}

/// 后端写出的各记录的 `(字段名, 归一化类型)` 序列。
fn backend_record_shapes(
    api: &[ApiType],
    written: &BTreeSet<String>,
) -> Result<BTreeMap<String, Vec<(String, String)>>, String> {
    let mut shapes = BTreeMap::new();
    for name in written {
        let shape = record_fields(api, name)?
            .into_iter()
            .map(|(field, ty)| (field.to_string(), normalize_json_type(&ty)))
            .collect();
        shapes.insert(name.clone(), shape);
    }
    Ok(shapes)
}

struct JsonDecoder<'a> {
    records: &'a [ApiType],
    next_local: usize,
}

impl JsonDecoder<'_> {
    fn decode(
        &mut self,
        source: &mut String,
        ty: &JsonType,
        wire: &str,
        indent: &str,
        record_stack: &mut Vec<String>,
    ) -> Result<String, String> {
        let local = format!("decoded{}", self.next_local);
        self.next_local += 1;
        match ty {
            JsonType::Record(name) => {
                if record_stack.contains(name) {
                    return Err(format!("recursive checked backend record `{name}`"));
                }
                record_stack.push(name.clone());
                let mut fields = Vec::new();
                for (field, ty) in record_fields(self.records, name)? {
                    let value = self.decode(
                        source,
                        &ty,
                        &format!("{wire}.{field}"),
                        indent,
                        record_stack,
                    )?;
                    fields.push(format!("{field}: {value}"));
                }
                record_stack.pop();
                writeln!(
                    source,
                    "{indent}let {local} {name} = {name} {{ {} }}",
                    fields.join(", ")
                )
                .unwrap();
            }
            JsonType::List(inner) => {
                let rows = format!("{local}_rows");
                let row = format!("{local}_row");
                writeln!(source, "{indent}let {rows} List = {wire}").unwrap();
                writeln!(source, "{indent}var {local} {} = []", ty.spelling()).unwrap();
                writeln!(source, "{indent}for {row} in {rows} {{").unwrap();
                let nested = format!("{indent}    ");
                let value = self.decode(source, inner, &row, &nested, record_stack)?;
                writeln!(source, "{nested}{local}.push({value})\n{indent}}}").unwrap();
            }
            JsonType::Optional(_) => return Err("nested optional checked backend response".into()),
            _ => {
                writeln!(source, "{indent}let {local} {} = {wire}", ty.spelling()).unwrap();
            }
        }
        Ok(local)
    }
}

/// Decode a named request object into the declared argument types in source
/// order, using the same record and collection representation as the client.
pub(crate) fn decode_backend_args(
    source: &mut String,
    endpoint: &EndpointContract,
    types: &[ApiType],
) -> Result<Vec<String>, String> {
    let indent = "            ";
    let mut decoder = JsonDecoder { records: types, next_local: 0 };
    endpoint.params.iter().enumerate().map(|(index, parameter)| {
        let ty = JsonType::parse(&parameter.declared_ty, types).ok_or_else(|| {
            format!("ACE/AV backend {}: unsupported type `{}` for `{}`", endpoint.path, parameter.declared_ty, parameter.name)
        })?;
        let wire = format!("input.{}", parameter.name);
        if let JsonType::Optional(inner) = ty {
            let local = format!("optional{index}");
            writeln!(source, "{indent}var {local} ?{} = None", inner.spelling()).unwrap();
            writeln!(source, "{indent}if {wire} != nil {{").unwrap();
            let value = decoder.decode(source, &inner, &wire, "                ", &mut Vec::new())?;
            writeln!(source, "{indent}    {local} = Some({value})\n{indent}}}").unwrap();
            Ok(local)
        } else {
            decoder.decode(source, &ty, &wire, indent, &mut Vec::new())
        }
    }).collect()
}

fn response_payload(endpoint: &EndpointContract) -> &str {
    let trimmed_resp = endpoint.response_decl.trim();
    if let Some(rest) = trimmed_resp.strip_prefix('~') {
        rest.trim()
    } else if let Some(inner) = trimmed_resp
        .strip_prefix("Future<")
        .and_then(|rest| rest.strip_suffix('>'))
    {
        inner.trim()
    } else {
        trimmed_resp
    }
}

pub(crate) fn optional_response_fields(
    route: &EndpointContract,
    types: &[ApiType],
) -> Result<Option<String>, String> {
    let Some(JsonType::Optional(inner)) = JsonType::parse(response_payload(route), types) else {
        return Ok(None);
    };
    let JsonType::Record(name) = *inner else {
        return Ok(None);
    };
    let fields = record_fields(types, &name)?
        .into_iter()
        .map(|(key, _)| format!("{key}: optional_result.{key}"))
        .collect::<Vec<_>>();
    Ok(Some(fields.join(", ")))
}

fn write_binding(
    source: &mut String,
    endpoint: &EndpointContract,
    types: &[ApiType],
    records: &mut BTreeSet<String>,
    target: BackendTarget,
) -> Result<(), String> {
    let name = &endpoint.fn_name;
    let unsupported = || format!("unsupported checked signature for `{name}`");
    let method = endpoint.method.as_str();
    let void_post = method == "POST" && endpoint.response == ResponseKind::Void;
    // PLAN-1134（T-02/T-03）：服务端声明 `T`、`~T` 或 `Future<T>` 都生成
    // **同一个单层 `~T`** UI 客户端（调用方 `.wait`；旧 parser 把 `~T` 记成
    // `Future<T>` 拼写）。
    let response_decl = response_payload(endpoint);
    if !identifier(name)
        || !matches!(method, "GET" | "POST" | "PUT" | "DELETE" | "PATCH")
        || (endpoint.response != ResponseKind::Json && !void_post)
    {
        return Err(unsupported());
    }
    let mut params = Vec::new();
    let mut fields = Vec::new();
    // GET/DELETE carry their non-path parameters as a query string, unless one
    // of them cannot be spelt there (see `payload_form` below).
    let query_only = matches!(method, "GET" | "DELETE");
    let mut as_query = query_only;
    let mut query: Vec<(String, String)> = Vec::new();
    for (index, param) in endpoint.params.iter().enumerate() {
        // PLAN-1134（T-03）：结构化请求体——记录形参按**它自己的类型**进客户端
        // 签名，JSON 体按服务端绑定器的既约形状 `{ <param>: <record> }` 投递
        // （后端 `bind_api_args_by_name` 按形参名取值，不认"整个体就是记录"）。
        // 递归/自引用记录在生成前具名拒；GET/DELETE 上的记录退回 payload 形。
        if let Some(JsonType::Record(record)) = JsonType::parse(&param.declared_ty, types)
            .filter(|_| param.source == ParamSource::Body && param.required)
        {
            request_record_is_finite(types, &record, &mut Vec::new()).map_err(|_| unsupported())?;
            params.push(format!("arg{index} {record}"));
            records.insert(record.clone());
            if !identifier(&param.name) {
                return Err(unsupported());
            }
            fields.push(format!("{}: arg{index}", param.name));
            if query_only {
                as_query = false;
            }
            continue;
        }
        // A `meta str` argument is the request-metadata convention the server
        // injects. The original Vue client sends it as a query key or body
        // field and never as a header, so the checked binding carries it the
        // same way and leaves its interpretation to the endpoint. A `str` path
        // parameter (`/api/articles/:slug`) is spelt into the URL.
        let ty = match (param.declared_ty.as_str(), param.required, param.source) {
            ("int" | "i32", true, ParamSource::Path | ParamSource::Query | ParamSource::Body) => {
                "int"
            }
            (
                "str" | "String",
                true,
                ParamSource::Path | ParamSource::Query | ParamSource::Body | ParamSource::Meta,
            ) => "str",
            ("bool", true, ParamSource::Query | ParamSource::Body) => "bool",
            // A required text-list body field (`tags []str`) is carried as a
            // checked text list and serialised as one JSON array field.
            ("[]str" | "List<str>", true, ParamSource::Body) => "List<Str>",
            _ => return Err(unsupported()),
        };
        // The checked profile can only spell `int` and text in a query string. A
        // bool or list parameter on GET/DELETE keeps the earlier JSON-payload
        // form instead, so an app that referenced such an endpoint still loads
        // (013's `remove_completed(done bool)`); that request is no more broken
        // than it was.
        if query_only && param.source != ParamSource::Path && matches!(ty, "bool" | "List<Str>") {
            as_query = false;
        }
        params.push(format!("arg{index} {ty}"));
        if param.source != ParamSource::Path {
            if !identifier(&param.name) {
                return Err(unsupported());
            }
            fields.push(format!("{}: arg{index}", param.name));
            let value = if ty == "int" {
                format!("arg{index}.to_string()")
            } else {
                format!("arg{index}")
            };
            query.push((param.name.clone(), value));
        }
    }
    let mut literal = format!("{}/api", target.prefix());
    let mut path = Vec::new();
    let segments = endpoint
        .path
        .strip_prefix("/api/")
        .ok_or_else(unsupported)?;
    let mut path_parameters = BTreeSet::new();
    for segment in segments.split('/') {
        if let Some(key) = segment
            .strip_prefix(':')
            .or_else(|| segment.strip_prefix('{')?.strip_suffix('}'))
        {
            let index = endpoint
                .params
                .iter()
                .position(|param| param.source == ParamSource::Path && param.name == key)
                .ok_or_else(unsupported)?;
            path_parameters.insert(index);
            literal.push('/');
            path.push(format!("{literal:?}"));
            // A text parameter is already URL text; an int is spelt.
            let declared = endpoint.params[index].declared_ty.trim();
            path.push(if matches!(declared, "int" | "i32") {
                format!("arg{index}.to_string()")
            } else {
                format!("arg{index}")
            });
            literal.clear();
        } else {
            if segment.is_empty()
                || !segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(unsupported());
            }
            literal.push('/');
            literal.push_str(segment);
        }
    }
    if endpoint.params.iter().enumerate().any(|(index, param)| {
        param.source == ParamSource::Path && !path_parameters.contains(&index)
    }) {
        return Err(unsupported());
    }
    let result = if void_post {
        None
    } else {
        let result = JsonType::parse(response_decl, types).ok_or_else(unsupported)?;
        result.record_names(records);
        Some(result)
    };
    // PLAN-1146 (015 `search_notes(query str)`): a parameterised GET used to
    // append its JSON payload after `?`, which no real backend parses. The
    // parameters now travel as `?name=value&name=value`. The checked profile
    // has no URL encoding, so values are spelt as they are.
    if query_only && (query.is_empty() || !as_query) {
        literal.push('?');
    }
    if !literal.is_empty() {
        path.push(format!("{literal:?}"));
    }
    for (position, (key, value)) in query.iter().enumerate() {
        if !as_query {
            break;
        }
        let separator = if position == 0 { '?' } else { '&' };
        path.push(format!("{:?} + {value}", format!("{separator}{key}=")));
    }
    let path = path.join(" + ");
    let params = params.join(", ");
    let fields = fields.join(", ");
    // PLAN-1134（T-02）：UI 客户端声明 `~T`——调用方显式 `.wait`，服务内部
    // 用原始声明类型。运行时值仍在客户端体内由 `Http` 车道挂起/续跑产出。
    if let Some(result) = &result {
        writeln!(source, "pub fn {name}({params}) ~{} {{", result.spelling()).unwrap();
    } else {
        writeln!(source, "pub fn {name}({params}) Str {{").unwrap();
    }
    writeln!(source, "    let url = {path}").unwrap();
    if !as_query {
        if fields.is_empty() {
            writeln!(source, "    let payload = \"{{}}\"").unwrap();
        } else {
            writeln!(source, "    let payload = json.stringify({{{fields}}})").unwrap();
        }
    }
    let Some(result) = result else {
        // An action endpoint can acknowledge an empty body. Its caller only
        // needs to observe the HTTP operation and any transport failure.
        // The widget MIR profile excludes Unit. Keep the transport's raw
        // string (possibly empty) without inventing a JSON response type.
        writeln!(source, "    return Http.post_json(url, payload)\n}}").unwrap();
        return Ok(());
    };
    let url = if as_query { "url" } else { "url + payload" };
    match method {
        "GET" => writeln!(source, "    let wire = Http.get_json({url})").unwrap(),
        "POST" => writeln!(
            source,
            "    let wire = json.parse(Http.post_json(url, payload))"
        )
        .unwrap(),
        "PUT" => writeln!(
            source,
            "    let wire = json.parse(Http.put_json(url, payload))"
        )
        .unwrap(),
        "PATCH" => writeln!(
            source,
            "    let wire = json.parse(Http.patch_json(url, payload))"
        )
        .unwrap(),
        "DELETE" => writeln!(source, "    let wire = json.parse(Http.delete({url}))").unwrap(),
        _ => unreachable!(),
    };
    let mut decoder = JsonDecoder {
        records: types,
        next_local: 0,
    };
    if let JsonType::Optional(inner) = result {
        // PLAN-1097 T-03b: the generated contract returns `~?T` (a future of
        // the optional), so a bare `None` has no expected type and the binder
        // rejects it. Bind the annotated optional first; the async return
        // wrapper takes it like the `Some(decoded)` return below.
        writeln!(
            source,
            "    let none_value ?{} = None",
            inner.spelling()
        )
        .unwrap();
        writeln!(source, "    if wire == nil {{ return none_value }}").unwrap();
        let value = decoder.decode(source, &inner, "wire", "    ", &mut Vec::new())?;
        writeln!(source, "    return Some({value})\n}}").unwrap();
    } else {
        let value = decoder.decode(source, &result, "wire", "    ", &mut Vec::new())?;
        writeln!(source, "    return {value}\n}}").unwrap();
    }
    Ok(())
}

/// PLAN-1273（D-1254-01）：`--source` 的源是否依赖**应用自己的后端**——
/// 工程根下有 `src/back/api.at`，且源要么导入 `back.api`，要么调用了合同里
/// 声明、而源里没有本地定义的端点。
///
/// 组件面的 prep 在合并 store 时会收走 `use back.api:` 行，所以不能只看导入；
/// 「调用了合同端点而不是本地函数」与包面处理模块别名是同一判据。没有工程
/// 后端、也不导入 `back.api` 的源返回 `Ok(false)`（行为不变）。源明明白白
/// 导入了 `back.api` 而工程里没有合同——具名拒（与包面同一码与文案）。
pub(super) fn source_uses_app_backend(source_path: &Path, src: &str) -> Result<bool, String> {
    // 三种导入拼写都算：`use back.api: a, b`、裸 `use back.api`、`use back.api::name`。
    let api_module = format!("{PACKAGE}.{MODULE}");
    let imports_api = src.lines().any(|line| {
        line.trim_start()
            .strip_prefix("use ")
            .is_some_and(|rest| rest.split([':', ' ']).next().is_some_and(|m| m.trim_end() == api_module))
    });
    let imports_api = imports_api
        || super::ace_source_prep::source_imports_app_backend(source_path, src)?;
    let api_at = source_path
        .ancestors()
        .find(|p| p.join("pac.at").is_file())
        .and_then(|root| {
            ["src/back/api.at", "src/api.at"]
                .into_iter()
                .map(|rel| root.join(rel))
                .find(|path| path.is_file())
        });
    let Some(api_at) = api_at else {
        if imports_api {
            return Err(format!(
                "source.age.back-api: missing back/api.at ({} imports back.api)",
                source_path.display()
            ));
        }
        return Ok(false);
    };
    Ok(imports_api || {
        crate::ui::ace_package_bridge::cache::read_watched_string(&api_at)
            .map(|text| {
                text.lines().any(|line| {
                    let Some(rest) = line
                        .trim()
                        .strip_prefix("pub fn ")
                        .or_else(|| line.trim().strip_prefix("fn "))
                    else {
                        return false;
                    };
                    let Some((name, after)) = rest.split_once('(') else {
                        return false;
                    };
                    let name = name.trim();
                    identifier(name)
                        && after.contains('{')
                        && !src.contains(&format!("fn {name}("))
                        && src.contains(&format!("{name}("))
                })
            })
            .unwrap_or(false)
    })
}

/// PLAN-115 r2 integration: the PLAN-115 prep carries its own contract inliner;
/// master builds a `back::api` unit through `append_contract`. This stub keeps the
/// prep call-site compiling while the inline path is disabled.
pub(super) fn contract_source(
    api_at: &Path,
    names: &std::collections::BTreeSet<String>,
) -> Result<String, String> {
    super::ace_back_api_legacy::contract_source(api_at, names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bindings(source: &str, names: &[&str]) -> String {
        let api = ApiExtractor::new()
            .extract_from_source(MODULE, source)
            .expect("parse back/api.at");
        let contract = ApiContract::build(&api);
        let mut out = String::new();
        let mut records = BTreeSet::new();
        for name in names {
            write_binding(
                &mut out,
                contract
                    .endpoints
                    .iter()
                    .find(|endpoint| endpoint.fn_name == *name)
                    .expect("declared endpoint"),
                &api.types,
                &mut records,
                BackendTarget::Scoped,
            )
            .expect("supported checked signature");
        }
        out
    }

    #[test]
    fn checked_post_without_response_dispatches_without_json_decoding() {
        let api = "#[api(method = \"POST\", path = \"/api/cancel\")]\npub fn cancel() {}";
        let out = bindings(api, &["cancel"]);
        assert_eq!(
            out,
            "pub fn cancel() Str {\n    let url = \"auto:back:/api/cancel\"\n    let payload = \"{}\"\n    return Http.post_json(url, payload)\n}\n"
        );
        // Compile through the checked widget profile. Text alone misses
        // inference, owned string and MIR profile failures.
        let project = scratch("post-action", Some(api));
        let entry = project.0.join("src/front/app.at");
        std::fs::write(
            &entry,
            r#"use back.api: cancel
widget App {
    msg { Stop }
    model { var stopped bool = false }
    view { button "Stop" { onclick: .Stop } }
    on { .Stop -> { cancel()
        .stopped = true
    } }
}
"#,
        )
        .unwrap();
        super::super::ace_node_desktop::NodeDesktopBridge::load_app_in(
            &entry, 1, &str::to_owned, None,
        )
        .expect("a POST action must compile in the desktop widget profile");
    }

    #[test]
    fn checked_optional_client_compiles_and_waits_once() {
        use super::super::ace_node_desktop::{BridgeEngine, NodeDesktopBridge};
        use super::super::ace_state_bridge::AceStateValue;

        let api = r#"pub type Note = { id: int }
#[api(method = "PATCH", path = "/api/notes/:id/pin")]
pub fn toggle_pin(id int) ?Note {
    if id == 8 { return Some(Note { id: 8 }) }
    let empty ?Note = None
    return empty
}
"#;
        let project = scratch("patch-wait", Some(api));
        let entry = project.0.join("src/front/app.at");
        std::fs::write(
            &entry,
            r#"use back.api: toggle_pin
widget App {
    msg { Pin }
    model { var count int = 0 }
    view { button "Pin" { onclick: .Pin } }
    on {
        .Pin -> {
            let note = toggle_pin(7).wait
            if note == None {
                .count += 1
            }
            let other = toggle_pin(8).wait
            if other != None {
                .count += other.id
            }
        }
    }
}
"#,
        )
        .unwrap();
        let mut bridge = NodeDesktopBridge::load_app_in(&entry, 1, &str::to_owned, None)
            .expect("compile an optional response through the checked desktop profile");
        let Some(BridgeEngine::Package(engine)) = bridge.engine.as_mut() else {
            panic!("expected checked package");
        };
        engine.mount("i0", Vec::new()).expect("mount");
        engine
            .dispatch("i0", "Pin")
            .expect("await optional response");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let fields = loop {
            if let Some((_, message, _, result)) = engine.poll_http_progress() {
                let states = result.expect("commit optional response");
                if message == "Pin" {
                    break states;
                }
            }
            assert!(std::time::Instant::now() < deadline, "Pin did not finish");
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert!(
            fields.contains(&("count".into(), AceStateValue::Int(9))),
            "{fields:?}"
        );
    }

    const META_API: &str = r#"
pub type User = { id: int }
#[api(method = "GET", path = "/api/user")]
pub fn current_user(meta str) User {
    return User { id: 0 }
}
#[api(method = "POST", path = "/api/articles")]
pub fn create_article(slug str, meta str) User {
    return User { id: 0 }
}
#[api(method = "GET", path = "/api/profiles/:username")]
pub fn get_profile(username str, meta List<int>) User {
    return User { id: 0 }
}
"#;

    #[test]
    fn plan111_meta_argument_travels_as_query_key_on_get() {
        let out = bindings(META_API, &["current_user"]);
        assert!(
            out.contains("pub fn current_user(arg0 str) ~User {"),
            "{out}"
        );
        // PLAN-1146: a GET carries its parameters as a query string, never as
        // a JSON payload appended after `?`.
        assert!(
            out.contains("let url = \"auto:back:/api/user\" + \"?meta=\" + arg0"),
            "{out}"
        );
        assert!(!out.contains("json.stringify({meta: arg0})"), "{out}");
        assert!(out.contains("Http.get_json(url)"), "{out}");
    }

    /// PLAN-1273：在系统临时目录里搭一个最小工程，返回工程根目录。
    fn scratch_project(tag: &str, api_at: Option<&str>) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "auto-ui-p1273-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let front = root.join("src/front");
        std::fs::create_dir_all(&front).unwrap();
        std::fs::write(root.join("pac.at"), "name: scratch\n").unwrap();
        if let Some(api) = api_at {
            std::fs::create_dir_all(root.join("src/back")).unwrap();
            std::fs::write(root.join("src/back/api.at"), api).unwrap();
        }
        root
    }

    /// 用完即删的临时工程。
    struct Scratch(std::path::PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(tag: &str, api_at: Option<&str>) -> Scratch {
        Scratch(scratch_project(tag, api_at))
    }

    const SCRATCH_API: &str = "#[api(method = \"GET\", path = \"/api/notes\")]\npub fn list_notes() []Note {\n    return []\n}\n";

    #[test]
    fn plan1273_reachable_store_imports_are_resolved_before_component_prep() {
        let root = scratch("store", Some(SCRATCH_API));
        let front = root.0.join("src/front");
        let app = front.join("app.at");
        std::fs::write(front.join("first.at"), "use second: S\n").unwrap();
        std::fs::write(front.join("second.at"), "use first: F\nuse back.api: list_notes\n").unwrap();
        std::fs::write(front.join("other.at"), "use other: O\n").unwrap();
        assert!(source_uses_app_backend(&app, "use first: F\nwidget App {}").unwrap());
        assert!(!source_uses_app_backend(&app, "use other: O\nwidget App {}").unwrap());
    }

    #[test]
    fn plan1273_a_source_without_a_project_root_cannot_resolve_its_backend_import() {
        let path = std::env::temp_dir().join("auto-ui-p1273-orphan-app.at");
        let err = source_uses_app_backend(&path, "use back.api: list_notes\n")
            .expect_err("an import without a contract is a named rejection");
        assert!(err.contains("source.age.back-api: missing back/api.at"), "{err}");
    }

    #[test]
    fn plan1273_an_imported_back_api_selects_the_app_backend() {
        let root = scratch("import", Some(SCRATCH_API));
        let path = root.0.join("src/front/app.at");
        for import in ["use back.api: list_notes", "use back.api", "use back.api::list_notes"] {
            assert!(
                source_uses_app_backend(&path, &format!("{import}\nwidget App {{}}\n")).unwrap(),
                "import spelling `{import}`"
            );
        }
    }

    /// 缺合同时，三种导入拼写都是具名拒。
    #[test]
    fn plan1273_every_import_spelling_without_a_contract_is_a_named_rejection() {
        let root = scratch("nocontract", None);
        let path = root.0.join("src/front/app.at");
        for import in ["use back.api: list_notes", "use back.api", "use back.api::list_notes"] {
            let err = source_uses_app_backend(&path, &format!("{import}\nwidget App {{}}\n"))
                .expect_err("an import without a contract is a named rejection");
            assert!(err.contains("source.age.back-api: missing back/api.at"), "`{import}`: {err}");
        }
    }

    /// 组件面的 prep 会收走导入行：只凭「调用了合同端点」也要认出来（015 的形态）。
    #[test]
    fn plan1273_a_call_to_a_contract_endpoint_selects_the_app_backend() {
        let root = scratch("call", Some(SCRATCH_API));
        let path = root.0.join("src/front/app.at");
        let src = "store S {\n    on { .Init -> { .notes = list_notes().wait } }\n}\nwidget App {}\n";
        assert!(source_uses_app_backend(&path, src).unwrap());
    }

    #[test]
    fn plan1273_a_local_function_with_the_endpoint_name_is_not_a_backend_call() {
        let root = scratch("local", Some(SCRATCH_API));
        let path = root.0.join("src/front/app.at");
        let src = "fn list_notes() int { return 0 }\nwidget App { on { .Go -> { .n = list_notes() } } }\n";
        assert!(!source_uses_app_backend(&path, src).unwrap());
    }

    #[test]
    fn plan1273_an_unrelated_source_in_a_backend_project_stays_on_the_component_lane() {
        let root = scratch("unrelated", Some(SCRATCH_API));
        let path = root.0.join("src/front/app.at");
        assert!(!source_uses_app_backend(&path, "widget App { model { var n int = 0 } }\n").unwrap());
    }

    /// 没有合同、也没有导入行：无从判断那个调用是端点——留在组件面（施工前行为）。
    #[test]
    fn plan1273_a_bare_call_in_a_project_without_a_contract_stays_on_the_component_lane() {
        let root = scratch("noapi", None);
        let path = root.0.join("src/front/app.at");
        assert!(!source_uses_app_backend(&path, ".notes = list_notes().wait\n").unwrap());
    }

    #[test]
    fn plan1146_a_parameterised_get_builds_a_query_string() {
        let out = bindings(
            r#"
pub type Note = { id int }
#[api(method = "GET", path = "/api/notes/search")]
pub fn search_notes(query str) []Note {
    return []
}
#[api(method = "GET", path = "/api/notes")]
pub fn list_notes() []Note {
    return []
}
#[api(method = "DELETE", path = "/api/notes/:id")]
pub fn delete_note(id int) bool {
    return true
}
"#,
            &["search_notes", "list_notes", "delete_note"],
        );
        let search = out.split("pub fn list_notes").next().unwrap();
        assert!(
            search.contains("let url = \"auto:back:/api/notes/search\" + \"?query=\" + arg0"),
            "{search}"
        );
        assert!(
            search.contains("Http.get_json(url)") && !search.contains("payload"),
            "{search}"
        );
        let list = out.split("pub fn list_notes").nth(1).unwrap();
        let list = list.split("pub fn delete_note").next().unwrap();
        assert!(
            list.contains("let url = \"auto:back:/api/notes?\""),
            "{list}"
        );
        let delete = out.split("pub fn delete_note").nth(1).unwrap();
        assert!(
            delete.contains("let url = \"auto:back:/api/notes/\" + arg0.to_string()"),
            "{delete}"
        );
        assert!(delete.contains("Http.delete(url)"), "{delete}");
    }

    #[test]
    fn plan111_meta_argument_travels_as_body_field_after_the_path_slug_on_post() {
        let out = bindings(META_API, &["create_article"]);
        assert!(
            out.contains("pub fn create_article(arg0 str, arg1 str) ~User {"),
            "{out}"
        );
        assert!(
            out.contains("let payload = json.stringify({slug: arg0, meta: arg1})"),
            "{out}"
        );
        assert!(out.contains("Http.post_json(url, payload)"), "{out}");
    }

    #[test]
    fn plan111_text_path_parameters_are_spelt_into_the_url() {
        let out = bindings(
            r#"
pub type Comment = { id: int }
#[api(method = "POST", path = "/api/articles/:slug/comments")]
pub fn create_comment(slug str, body str, author str) Comment {
    return Comment { id: 0 }
}
#[api(method = "GET", path = "/api/profiles/:username")]
pub fn get_profile(username str) Comment {
    return Comment { id: 0 }
}
"#,
            &["create_comment", "get_profile"],
        );
        let create = out.split("pub fn get_profile").next().unwrap();
        assert!(
            create.contains("let url = \"auto:back:/api/articles/\" + arg0 + \"/comments\""),
            "{create}"
        );
        assert!(
            create.contains("let payload = json.stringify({body: arg1, author: arg2})"),
            "{create}"
        );
        let profile = out.split("pub fn get_profile").nth(1).unwrap();
        assert!(
            profile.contains("let url = \"auto:back:/api/profiles/\" + arg0 + \"?\""),
            "{profile}"
        );
        assert!(profile.contains("Http.get_json(url)"), "{profile}");
    }

    #[test]
    fn plan111_put_endpoints_send_the_body_without_a_query() {
        let out = bindings(
            r#"
pub type Article = { id: int }
#[api(method = "PUT", path = "/api/articles/:slug")]
pub fn update_article(slug str, title str, description str, body str) Article {
    return Article { id: 0 }
}
"#,
            &["update_article"],
        );
        assert!(
            out.contains("pub fn update_article(arg0 str, arg1 str, arg2 str, arg3 str) ~Article {"),
            "{out}"
        );
        assert!(
            out.contains(r##"let url = "auto:back:/api/articles/" + arg0"##),
            "{out}"
        );
        assert!(
            out.contains(
                "let payload = json.stringify({title: arg1, description: arg2, body: arg3})"
            ),
            "{out}"
        );
        assert!(
            out.contains("let wire = json.parse(Http.put_json(url, payload))"),
            "{out}"
        );
    }

    #[test]
    fn plan1146_consumers_import_an_isomorphic_backend_record_and_keep_their_own_otherwise() {
        let mut units = vec![
            PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "same".into(),
                source: format!(
                    "use {PACKAGE}.{MODULE}: list_notes\ntype Note {{\n    id int\n    title str\n}}\nstore S {{\n}}\n"
                ),
                provider: None,
            },
            PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "different".into(),
                source: format!(
                    "use {PACKAGE}.{MODULE}: list_notes\ntype Note {{\n    id int\n    extra bool\n}}\n"
                ),
                provider: None,
            },
            PackageModuleInput {
                package: "app".into(),
                version: "1.0.0".into(),
                id: "no-import".into(),
                source: "type Note {\n    id int\n    title Str\n}\n".into(),
                provider: None,
            },
        ];
        let shapes = BTreeMap::from([(
            "Note".to_string(),
            vec![
                ("id".to_string(), "int".to_string()),
                ("title".to_string(), "str".to_string()),
            ],
        )]);
        share_record_declarations(&mut units, &shapes);
        assert_eq!(
            units[0].source,
            format!("use {PACKAGE}.{MODULE}: list_notes, Note\nstore S {{\n}}\n")
        );
        // 字段不同构：保留自己的副本。
        assert_eq!(
            units[1].source,
            format!(
                "use {PACKAGE}.{MODULE}: list_notes\ntype Note {{\n    id int\n    extra bool\n}}\n"
            )
        );
        // 没有从后端导入：原样。
        assert_eq!(
            units[2].source,
            "type Note {\n    id int\n    title Str\n}\n"
        );
    }

    #[test]
    fn plan1146_declared_type_spellings_are_normalised() {
        assert_eq!(normalize_declared_type("Str"), "str");
        assert_eq!(normalize_declared_type("String"), "str");
        assert_eq!(normalize_declared_type("i32"), "int");
        assert_eq!(normalize_declared_type("[]str"), "list<str>");
        assert_eq!(normalize_declared_type("List<Str>"), "list<str>");
        assert_eq!(normalize_declared_type("?Note"), "opt<Note>");
        assert_eq!(
            declared_shape(&[
                "    id int".to_string(),
                "    // x".to_string(),
                "    tags []str".to_string(),
            ]),
            vec![
                ("id".to_string(), "int".to_string()),
                ("tags".to_string(), "list<str>".to_string()),
            ]
        );
    }

    #[test]
    fn plan1146_patch_endpoints_and_text_list_bodies_are_bound() {
        let out = bindings(
            r#"
pub type Note = { id: int }
#[api(method = "PATCH", path = "/api/notes/:id/pin")]
pub fn toggle_pin(id int) ?Note {
    return Note { id: 0 }
}
#[api(method = "PUT", path = "/api/notes/:id/tags")]
pub fn update_tags(id int, tags []str) ?Note {
    return Note { id: 0 }
}
"#,
            &["toggle_pin", "update_tags"],
        );
        let pin = out.split("pub fn update_tags").next().unwrap();
        assert!(
            pin.contains("let wire = json.parse(Http.patch_json(url, payload))"),
            "{pin}"
        );
        assert!(pin.contains("pub fn toggle_pin(arg0 int) ~?Note {"), "{pin}");
        assert!(pin.contains("let none_value ?Note = None"), "{pin}");
        assert!(pin.contains("if wire == nil { return none_value }"), "{pin}");
        assert!(
            out.contains("pub fn update_tags(arg0 int, arg1 List<Str>) ~?Note {"),
            "{out}"
        );
        assert!(
            out.contains("let payload = json.stringify({tags: arg1})"),
            "{out}"
        );
        assert!(out.contains("Http.put_json(url, payload)"), "{out}");
    }

    #[test]
    fn plan1146_a_text_list_outside_the_body_is_still_unsupported() {
        let api = ApiExtractor::new()
            .extract_from_source(
                MODULE,
                r#"
pub type Note = { id: int }
#[api(method = "GET", path = "/api/notes/search")]
pub fn search_notes(query []str) []Note {
    return []
}
"#,
            )
            .unwrap();
        let contract = ApiContract::build(&api);
        let err = write_binding(
            &mut String::new(),
            &contract.endpoints[0],
            &api.types,
            &mut BTreeSet::new(),
            BackendTarget::Scoped,
        )
        .unwrap_err();
        assert_eq!(err, "unsupported checked signature for `search_notes`");
    }

    #[test]
    fn plan1146_a_bool_parameter_keeps_the_payload_form_on_get_and_delete() {
        let api = r#"
pub type Note = { id int }
#[api(method = "GET", path = "/api/notes")]
pub fn list_notes(pinned bool) []Note {
    return []
}
#[api(method = "DELETE", path = "/api/notes/completed")]
pub fn remove_completed(done bool) bool {
    return true
}
#[api(method = "POST", path = "/api/notes")]
pub fn find_notes(pinned bool) []Note {
    return []
}
"#;
        let api = ApiExtractor::new().extract_from_source(MODULE, api).unwrap();
        let contract = ApiContract::build(&api);
        let bind = |name: &str| {
            let mut out = String::new();
            write_binding(
                &mut out,
                contract
                    .endpoints
                    .iter()
                    .find(|e| e.fn_name == name)
                    .unwrap(),
                &api.types,
                &mut BTreeSet::new(),
                BackendTarget::Scoped,
            )
            .unwrap();
            out
        };
        // A bool cannot be spelt into a query string: the binding keeps the
        // earlier JSON-payload form so the app still loads (013 does this).
        let get = bind("list_notes");
        assert!(get.contains("let url = \"auto:back:/api/notes?\""), "{get}");
        assert!(
            get.contains("let payload = json.stringify({pinned: arg0})"),
            "{get}"
        );
        assert!(get.contains("Http.get_json(url + payload)"), "{get}");
        let delete = bind("remove_completed");
        assert!(delete.contains("Http.delete(url + payload)"), "{delete}");
        let post = bind("find_notes");
        assert!(
            post.contains("let payload = json.stringify({pinned: arg0})"),
            "{post}"
        );
        assert!(post.contains("Http.post_json(url, payload)"), "{post}");
    }

    #[test]
    fn plan111_a_parameter_outside_the_checked_shapes_is_still_unsupported() {
        let api = ApiExtractor::new()
            .extract_from_source(MODULE, META_API)
            .unwrap();
        let contract = ApiContract::build(&api);
        let err = write_binding(
            &mut String::new(),
            &contract.endpoints[2],
            &api.types,
            &mut BTreeSet::new(),
            BackendTarget::Scoped,
        )
        .unwrap_err();
        assert_eq!(err, "unsupported checked signature for `get_profile`");
    }
}

#[cfg(test)]
mod plan1134_tests {
    use super::*;

    fn unit(id: &str, source: &str) -> PackageModuleInput {
        PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }
    }

    /// PLAN-1134（T-02/T-03）：the generated UI client declares `~T` even when
    /// the service declared a plain `T`. 025's real contract is the fixture.
    #[test]
    fn p1134_generated_clients_declare_deferred_results() {
        let app_at = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/ui/025-sys-monitor/src/front/app.at");
        let store_path = app_at.parent().expect("front dir").join("sys_store.at");
        let store = std::fs::read_to_string(&store_path).expect("read 025 sys_store.at");
        let mut units = vec![unit("sys_store", &store)];
        append_contract(&app_at, &mut units, BackendTarget::Scoped)
            .expect("the 025 contract must append");
        let generated = &units.last().expect("appended back::api unit").source;
        assert!(
            generated.contains("pub fn system_snapshot() ~Snapshot {"),
            "the client must declare `~Snapshot`: {generated}"
        );
        assert!(
            generated.contains("pub fn kill_process(arg0 int) ~bool {"),
            "the client must declare `~bool`: {generated}"
        );
    }

    /// PLAN-1134（T-02）：a service that already declares `~T` yields the same
    /// single-layer `~T` client (never `~~T` and never a plain `T`).
    #[test]
    fn p1134_deferred_service_declaration_keeps_one_deferred_layer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let proj = dir.path();
        std::fs::create_dir_all(proj.join("src/back")).unwrap();
        std::fs::create_dir_all(proj.join("src/front")).unwrap();
        std::fs::write(
            proj.join("src/back/api.at"),
            "#[api(method = \"GET\", path = \"/api/snap\")]\npub fn snap() ~int {\n    return 1\n}\n",
        )
        .unwrap();
        let app_at = proj.join("src/front/app.at");
        let consumer = "use back.api: snap\nwidget Probe {\n    view {\n        text \"x\" {\n        }\n    }\n    on {\n        .Go -> {\n            let v = snap().wait\n        }\n    }\n}\n";
        let mut units = vec![unit("app", consumer)];
        append_contract(&app_at, &mut units, BackendTarget::Scoped)
            .expect("a `~T` service declaration must append");
        let generated = &units.last().expect("appended back::api unit").source;
        assert!(
            generated.contains("pub fn snap() ~int {"),
            "exactly one deferred layer: {generated}"
        );
        assert!(
            !generated.contains("~~int"),
            "never a doubled deferred layer: {generated}"
        );
    }
}

#[cfg(test)]
mod plan1134_structured_body_tests {
    use super::*;

    fn unit(id: &str, source: &str) -> PackageModuleInput {
        PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }
    }

    fn project(api: &str, consumer: &str) -> Result<String, String> {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("src/back")).unwrap();
        std::fs::create_dir_all(dir.path().join("src/front")).unwrap();
        std::fs::write(dir.path().join("src/back/api.at"), api).unwrap();
        let app_at = dir.path().join("src/front/app.at");
        std::fs::write(&app_at, consumer).unwrap();
        let mut units = vec![unit("app", consumer)];
        append_contract(&app_at, &mut units, BackendTarget::Scoped)?;
        Ok(units.last().expect("appended").source.clone())
    }

    /// PLAN-1134（T-03）：结构化请求——记录形参按自己的类型进客户端签名，
    /// JSON 体按服务端绑定器的既约形状 `{ <param>: <record> }` 投递。
    #[test]
    fn record_parameter_rides_its_parameter_name() {
        let api = concat!(
            "pub type Query { start int, limit int }\n",
            "#[api(method = \"POST\", path = \"/api/window\")]\n",
            "pub fn query_window(q Query) int {\n    return q.start\n}\n",
        );
        let consumer = "use back.api: query_window, Query\nwidget Probe {\n    view {\n        text \"x\" {\n        }\n    }\n    on {\n        .Go -> {\n            let r = query_window(Query { start: 0, limit: 10 }).wait\n        }\n    }\n}\n";
        let generated = project(api, consumer).expect("a record body must be accepted");
        assert!(
            generated.contains("pub fn query_window(arg0 Query) ~int {"),
            "the client takes the record by value: {generated}"
        );
        assert!(
            generated.contains("let payload = json.stringify({q: arg0})"),
            "the record rides its parameter name (the server binder reads by name): {generated}"
        );
        assert!(
            generated.contains("pub type Query {"),
            "the record type is emitted for the caller: {generated}"
        );
    }

    /// PLAN-1135（T-02 / V-01）：相册窗口端点的生成客户端——嵌套记录请求体按形参名
    /// 投递，响应是带记录数组的结构化结果，调用方 `.wait` 一层。
    ///
    /// 生成面如此；**装载面不接受**：记录形参的客户端在 widget 运行时 MIR 校验被拒
    /// （`mir.dyn.whitelist`，PLAN-1135 §9 D-1135-6），所以 029 的两个窗口端点改用
    /// 标量形参（下一例）。本例只钉生成器的记录形参形状。
    #[test]
    fn plan1135_photo_window_client_posts_the_nested_record_by_parameter_name() {
        let api = concat!(
            "pub type PhotoQuery { dir str, search str, sort str }
",
            "pub type PhotoWindowRequest { query PhotoQuery, start int, limit int, snapshot str }
",
            "pub type PhotoItem { id str, title str, sort_key int }
",
            "pub type PhotoWindow { status str, start int, items []PhotoItem, total int, has_more bool, snapshot str }
",
            "#[api(method = \"POST\", path = \"/api/photos/window\")]
",
            "pub fn photo_window(req PhotoWindowRequest) PhotoWindow {
",
            "    return {status: \"unavailable\", start: 0, items: [], total: 0, has_more: false, snapshot: \"\"}
",
            "}
",
        );
        let consumer = "use back.api: photo_window, PhotoWindowRequest, PhotoQuery
widget Probe {
    view {
        text \"x\" {
        }
    }
    on {
        .Go -> {
            let w = photo_window(PhotoWindowRequest { query: PhotoQuery { dir: \"\", search: \"\", sort: \"mtime_desc\" }, start: 0, limit: 12, snapshot: \"\" }).wait
        }
    }
}
";
        let generated =
            project(api, consumer).expect("the gallery window contract must be accepted");
        for expected in [
            "pub fn photo_window(arg0 PhotoWindowRequest) ~PhotoWindow {",
            "let payload = json.stringify({req: arg0})",
            "/api/photos/window",
            "pub type PhotoWindowRequest {",
            "pub type PhotoWindow {",
        ] {
            assert!(
                generated.contains(expected),
                "missing `{expected}` in:
{generated}"
            );
        }
        assert!(
            !generated.contains("~~PhotoWindow"),
            "the client stays a single layer: {generated}"
        );
    }

    /// 记录形参与标量形参可以并存（都按形参名进体）；递归记录仍具名拒。
    #[test]
    fn recursive_record_shapes_stay_rejected() {
        let api = concat!(
            "pub type Node { name str, next Node }\n",
            "#[api(method = \"POST\", path = \"/api/node\")]\n",
            "pub fn save(n Node) int {\n    return 1\n}\n",
        );
        let error = project(api, "use back.api: save, Node\nwidget Probe {\n    view {\n        text \"x\" {\n        }\n    }\n    on {\n        .Go -> {\n            let r = save(Node { name: \"a\", next: .seed }).wait\n        }\n    }\n}\n")
            .expect_err("a recursive record stays unsupported");
        assert!(
            error.contains("unsupported")
                || error.contains("recursive")
                || error.contains("source."),
            "{error}"
        );
    }
}

/// PLAN-1135（T-02 余项）：029 自己的 `src/back/api.at` 声明两个窗口端点后，
/// 生成的 UI 客户端带上它们——形参是标量（记录形参过不了 widget 运行时 MIR 校验）、
/// 按形参名进体、结果是带记录数组的结构化值、只等一层。
#[cfg(test)]
mod plan1135_gallery_api_tests {
    use super::*;

    fn unit(id: &str, source: &str) -> PackageModuleInput {
        PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }
    }

    #[test]
    fn plan1135_the_gallery_api_yields_its_window_clients() {
        let api = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/ui/029-photo-gallery/src/back/api.at"),
        )
        .expect("read the gallery api.at");
        let consumer = "use back.api: photo_window, photo_neighbors\nwidget Probe {\n    msg { Go }\n    view {\n        text \"x\" {\n        }\n    }\n    on {\n        .Go -> {\n            let w = photo_window(\"\", \"\", \"mtime_desc\", 0, 12, \"\").wait\n            let n = photo_neighbors(\"\", \"\", \"mtime_desc\", \"\").wait\n        }\n    }\n}\n";
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("src/back")).unwrap();
        std::fs::create_dir_all(dir.path().join("src/front")).unwrap();
        std::fs::write(dir.path().join("src/back/api.at"), &api).unwrap();
        let app_at = dir.path().join("src/front/app.at");
        std::fs::write(&app_at, consumer).unwrap();
        let mut units = vec![unit("app", consumer)];
        append_contract(&app_at, &mut units, BackendTarget::Scoped)
            .unwrap_or_else(|error| panic!("the gallery api must be accepted: {error}"));
        let generated = units.last().expect("appended").source.clone();
        for expected in [
            "pub fn photo_window(arg0 str, arg1 str, arg2 str, arg3 int, arg4 int, arg5 str) ~PhotoWindow {",
            "pub fn photo_neighbors(arg0 str, arg1 str, arg2 str, arg3 str) ~PhotoNeighbors {",
            "let payload = json.stringify({dir: arg0, search: arg1, sort: arg2, start: arg3, limit: arg4, snapshot: arg5})",
            "let payload = json.stringify({dir: arg0, search: arg1, sort: arg2, id: arg3})",
            "/api/photos/window",
            "/api/photos/neighbors",
        ] {
            assert!(
                generated.contains(expected),
                "missing `{expected}` in:\n{generated}"
            );
        }
        assert!(!generated.contains("~~"), "single layer only:\n{generated}");
    }
}

#[cfg(test)]
mod plan1174_store_projection_tests {
    use super::*;

    fn unit(id: &str, source: &str) -> PackageModuleInput {
        PackageModuleInput {
            package: "app".into(),
            version: "1.0.0".into(),
            id: id.into(),
            source: source.into(),
            provider: None,
        }
    }

    /// PLAN-1174 V-01 positive: 017-chat and 018-book-reader bare `[]` store
    /// fields project to their unique checked `List<Record>` contracts.
    #[test]
    fn p1174_projects_017_and_018_bare_store_lists_from_unique_back_api() {
        let chat_app = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/ui/017-chat/src/front/app.at");
        let chat_store = std::fs::read_to_string(
            chat_app.parent().unwrap().join("chat_store.at"),
        )
        .unwrap();
        let chat_entry = std::fs::read_to_string(&chat_app).unwrap();
        let mut units = vec![unit("app", &chat_entry), unit("chat_store", &chat_store)];
        project_store_http_lists(&chat_app, &mut units);
        assert!(
            units[1].source.contains("var contacts List<Contact> = []"),
            "{}",
            units[1].source
        );
        assert!(
            units[1].source.contains("var messages List<Message> = []"),
            "{}",
            units[1].source
        );
        assert!(
            units[1].source.contains(".contacts = list_contacts().wait"),
            "{}",
            units[1].source
        );
        assert!(
            units[0].source.contains("use back.api:") && units[0].source.contains("Contact"),
            "{}",
            units[0].source
        );

        let book_app = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/ui/018-book-reader/src/front/app.at");
        let book_store = std::fs::read_to_string(
            book_app.parent().unwrap().join("book_store.at"),
        )
        .unwrap();
        let book_entry = std::fs::read_to_string(&book_app).unwrap();
        let mut units = vec![unit("app", &book_entry), unit("book_store", &book_store)];
        project_store_http_lists(&book_app, &mut units);
        assert!(
            units[1].source.contains("var books List<Book> = []"),
            "{}",
            units[1].source
        );
        assert!(
            units[1].source.contains(".books = list_books().wait"),
            "{}",
            units[1].source
        );
    }

    /// PLAN-1174 V-01 negative: bare list with unknown endpoint or conflicting
    /// record types across assignments stays unprojected bare `[]`.
    #[test]
    fn p1174_leaves_unknown_or_conflicting_bare_store_lists_unprojected() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/back")).unwrap();
        std::fs::create_dir_all(dir.path().join("src/front")).unwrap();
        std::fs::write(
            dir.path().join("src/back/api.at"),
            r#"pub type A = { id: int }
pub type B = { id: int }
#[api(method = "GET", path = "/api/a")]
pub fn list_a() []A { return [] }
#[api(method = "GET", path = "/api/b")]
pub fn list_b() []B { return [] }
"#,
        )
        .unwrap();
        let app_at = dir.path().join("src/front/app.at");
        let store = r#"store Mixed {
    model {
        var unknown = []
        var conflict = []
    }
    msg { Load }
    on {
        .Load -> {
            .unknown = Http.get_json("/api/missing")
            .conflict = Http.get_json("/api/a")
            .conflict = Http.get_json("/api/b")
        }
    }
}
"#;
        let mut units = vec![unit("mixed", store)];
        project_store_http_lists(&app_at, &mut units);
        assert!(units[0].source.contains("var unknown = []"), "{}", units[0].source);
        assert!(units[0].source.contains("var conflict = []"), "{}", units[0].source);
    }

    #[test]
    fn bare_use_back_api_synthesizes_only_referenced_endpoints() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/back")).unwrap();
        std::fs::create_dir_all(dir.path().join("src/front")).unwrap();
        std::fs::write(
            dir.path().join("src/back/api.at"),
            r#"#[api(method = "POST", path = "/api/term/tick")]
pub fn get_lines() []str { return [] }
#[api(method = "POST", path = "/api/term/unused")]
pub fn unused_endpoint() int { return 0 }
"#,
        )
        .unwrap();
        let app_at = dir.path().join("src/front/app.at");
        let app_src = r#"use back.api

widget App {
    model {
        var lines []str = []
    }
    msg { Tick }
    view {
        col {
            text "ok" {}
        }
    }
    on {
        .Tick -> {
            .lines = api.get_lines()
        }
    }
}
"#;
        let mut units = vec![unit("app", app_src)];
        let resolved = append_contract(&app_at, &mut units, BackendTarget::Scoped).unwrap();
        assert!(resolved.is_some());
        let back_unit = units
            .iter()
            .find(|u| u.package == PACKAGE && u.id == MODULE)
            .expect("synthesized back::api unit");
        assert!(back_unit.source.contains("pub fn get_lines()"), "{}", back_unit.source);
        assert!(
            !back_unit.source.contains("unused_endpoint"),
            "unreferenced endpoint should be skipped: {}",
            back_unit.source
        );
    }
}
