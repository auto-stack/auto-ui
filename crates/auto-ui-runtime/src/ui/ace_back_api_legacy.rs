//! Bind declared backend functions to the checked widget HTTP lane.
//!
//! PLAN-115（019-video-app 双端）：除标量与 `[]str` 结果外，合同还承接**受检记录**
//! ——`[]T` 返回按 `List`（Dyn）逐元素物化成记录列表；`?T` 返回同样物化成 0/1 元素
//! 列表（受检 model 字段不能持有记录标量，`ace_source_prep` 的 `?T` 归一读同一形状）。
//! 记录类型声明取自原 `api.at` 的 `pub type`，按包面文法（`pub type T {` 逐行字段，
//! 无逗号）发射进合同单元。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use ace_core::source::packages::PackageModuleInput;
use auto_lang_core::api::{ApiEndpoint, ApiExtractor, ApiModule, ApiType, ResponseKind};

pub(super) const PACKAGE: &str = "back";
pub(super) const MODULE: &str = "api";
pub(super) const SCOPED_URL: &str = "auto:back:";

/// `back/api.at` 的路径（自工程入口向上找）。
pub(super) fn back_api_entry(app_at: &std::path::Path) -> Option<std::path::PathBuf> {
    app_at
        .ancestors()
        .skip(1)
        .take(3)
        .find_map(auto_lang_core::config::resolve_back_api)
}

/// 按导入符号生成**合同源**（记录类型声明 + 绑定函数），供 prep 内联进消费单元。
///
/// 独立 `back::api` 模块单元在包面模块文法里不收列表返回位（`[]T`/`List<T>` 两种
/// 拼写都被拒），而同一形放在消费单元内可装载——故 019 的路线是内联，单元来源与
/// 端点绑定共用这一份生成器。
pub(super) fn contract_source(
    api_at: &std::path::Path,
    names: &std::collections::BTreeSet<String>,
) -> Result<String, String> {
    let error = |message: String| format!("source.age.back-api: {}: {message}", api_at.display());
    let source = crate::ui::ace_package_bridge::cache::read_watched_string(api_at)
        .map_err(|err| error(err.to_string()))?;
    let ast = auto_lang_core::Parser::from(source.as_str())
        .parse()
        .map_err(|err| error(err.to_string()))?;
    let api = ApiExtractor::new().extract(MODULE, &ast.stmts);
    let mut contracts = ContractTypes::default();
    let mut bindings = String::new();
    for name in names {
        // 记录类型名由消费单元的 `use` 一同带入，不是端点——跳过；既不是端点也不是
        // 已声明类型的符号照旧具名拒。
        let is_type = api.types.iter().any(|ty| ty.name == *name);
        let mut matches = api
            .endpoints
            .iter()
            .filter(|endpoint| endpoint.fn_name == *name);
        let Some(endpoint) = matches.next() else {
            if is_type {
                continue;
            }
            return Err(error(format!("undeclared endpoint `{name}`")));
        };
        if matches.next().is_some() {
            return Err(error(format!("ambiguous endpoint `{name}`")));
        }
        write_binding(&mut bindings, &mut contracts, endpoint, &api, &error)?;
    }
    let mut contract = contracts.emit();
    contract.push_str(&bindings);
    if let Ok(dump) = std::env::var("P115_CONTRACT_DUMP") {
        let _ = std::fs::write(&dump, &contract);
    }
    Ok(contract)
}

pub(super) fn legacy_append_contract(
    app_at: &std::path::Path,
    units: &mut Vec<PackageModuleInput>,
) -> Result<Option<std::path::PathBuf>, String> {
    // 逐单元文本扫描导入符号（不用单单元包面 inspection：跨单元 store 的页单元在
    // 单单元面必然回退成项级错误，那与合同无关）。
    let mut names = BTreeSet::new();
    for unit in units.iter() {
        for line in unit.source.lines() {
            let Some(rest) = line.trim_start().strip_prefix("use ") else {
                continue;
            };
            let Some((module, symbols)) = rest.split_once(':') else {
                continue;
            };
            if module.trim() != "back.api" {
                continue;
            }
            for symbol in symbols.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                names.insert(symbol.to_string());
            }
        }
    }
    if names.is_empty() {
        return Ok(None);
    }
    let path = app_at
        .ancestors()
        .skip(1)
        .take(3)
        .find_map(auto_lang_core::config::resolve_back_api)
        .ok_or_else(|| "source.age.back-api: missing back/api.at".to_string())?;
    let error = |message: String| format!("source.age.back-api: {}: {message}", path.display());
    let source = crate::ui::ace_package_bridge::cache::read_watched_string(&path)
        .map_err(|err| error(err.to_string()))?;
    let ast = auto_lang_core::Parser::from(source.as_str())
        .parse()
        .map_err(|err| error(err.to_string()))?;
    let api = ApiExtractor::new().extract(MODULE, &ast.stmts);
    let mut contracts = ContractTypes::default();
    let mut bindings = String::new();
    for name in names {
        // 记录类型名由消费单元的 `use` 一同带入，不是端点——跳过；既不是端点也不是
        // 已声明类型的符号照旧具名拒。
        let is_type = api.types.iter().any(|ty| ty.name == name);
        let mut matches = api
            .endpoints
            .iter()
            .filter(|endpoint| endpoint.fn_name == name);
        let Some(endpoint) = matches.next() else {
            if is_type {
                continue;
            }
            return Err(error(format!("undeclared endpoint `{name}`")));
        };
        if matches.next().is_some() {
            return Err(error(format!("ambiguous endpoint `{name}`")));
        }
        write_binding(&mut bindings, &mut contracts, endpoint, &api, &error)?;
    }
    if bindings.is_empty() {
        return Ok(None);
    }
    let mut unit_source = contracts.emit();
    unit_source.push_str(&bindings);
    if let Ok(dump) = std::env::var("P115_CONTRACT_DUMP") {
        let _ = std::fs::write(&dump, &unit_source);
    }
    units.push(PackageModuleInput {
        package: PACKAGE.into(),
        version: "1.0.0".into(),
        id: MODULE.into(),
        source: unit_source,
        provider: None,
    });
    Ok(Some(path))
}

/// 合同单元要发射的记录声明（`[]T` 的 `T`）。
#[derive(Default)]
struct ContractTypes {
    records: BTreeMap<String, Vec<(String, String)>>,
}

impl ContractTypes {
    fn need_record(&mut self, name: &str, api: &ApiModule) -> Result<(), String> {
        if self.records.contains_key(name) {
            return Ok(());
        }
        let declared = api
            .types
            .iter()
            .find(|ty| ty.name == name)
            .ok_or_else(|| format!("record `{name}` is not declared in back/api.at"))?;
        self.records.insert(name.to_string(), record_fields(declared)?);
        Ok(())
    }

    fn emit(&self) -> String {
        let mut out = String::new();
        for (name, fields) in &self.records {
            writeln!(out, "pub type {name} {{").unwrap();
            for (field, ty) in fields {
                writeln!(out, "    {field}: {ty}").unwrap();
            }
            writeln!(out, "}}").unwrap();
        }
        out
    }
}

/// 一个记录类型的字段（名 + 包面类型拼写）。只接标量字段——嵌套记录/列表进合同
/// 需要递归物化，本计划不用，具名拒绝（不猜）。
fn record_fields(declared: &ApiType) -> Result<Vec<(String, String)>, String> {
    let unsupported = || {
        format!(
            "unsupported field type in record `{}` (only scalar fields bind)",
            declared.name
        )
    };
    let mut fields = Vec::new();
    for field in &declared.fields {
        if field.optional {
            return Err(unsupported());
        }
        let ty = match field.ty.as_str() {
            "int" | "i32" => "int",
            "str" | "String" | "Str" => "str",
            "bool" => "bool",
            "float" | "f32" | "f64" => "float",
            _ => return Err(unsupported()),
        };
        fields.push((field.name.clone(), ty.to_string()));
    }
    if fields.is_empty() {
        return Err(format!("record `{}` declares no fields", declared.name));
    }
    Ok(fields)
}

fn param_ty(spelled: &str) -> Option<&'static str> {
    match spelled {
        "str" | "String" | "Str" => Some("str"),
        "int" | "i32" => Some("int"),
        "bool" => Some("bool"),
        _ => None,
    }
}

/// 记录结果的种类（由 `return_type` 决定）。
enum ResultKind {
    Scalar(&'static str),
    TextList,
    RecordList(String),
    OptionalRecord(String),
}

fn result_kind(return_type: &str, api: &ApiModule, error: &dyn Fn(String) -> String) -> Result<ResultKind, String> {
    let unsupported = || error(format!("unsupported checked signature for result `{return_type}`"));
    let trimmed = return_type.trim();
    match trimmed {
        "str" | "String" => return Ok(ResultKind::Scalar("Str")),
        "int" | "i32" => return Ok(ResultKind::Scalar("int")),
        "bool" => return Ok(ResultKind::Scalar("bool")),
        "[]str" | "List<str>" | "List<String>" | "List<Str>" | "[]Str" => {
            return Ok(ResultKind::TextList)
        }
        _ => {}
    }
    let is_declared = |name: &str| api.types.iter().any(|ty| ty.name == name);
    if let Some(inner) = trimmed
        .strip_prefix("[]")
        .or_else(|| trimmed.strip_prefix("List<").and_then(|rest| rest.strip_suffix('>')))
    {
        if is_declared(inner.trim()) {
            return Ok(ResultKind::RecordList(inner.trim().to_string()));
        }
        return Err(unsupported());
    }
    if let Some(inner) = trimmed.strip_prefix('?') {
        if is_declared(inner.trim()) {
            return Ok(ResultKind::OptionalRecord(inner.trim().to_string()));
        }
    }
    Err(unsupported())
}

fn write_binding(
    source: &mut String,
    contracts: &mut ContractTypes,
    endpoint: &ApiEndpoint,
    api: &ApiModule,
    error: &dyn Fn(String) -> String,
) -> Result<(), String> {
    let name = &endpoint.fn_name;
    let unsupported = || error(format!("unsupported checked signature for `{name}`"));
    let method = endpoint.method();
    let path = endpoint.path();
    if !matches!(method.as_str(), "GET" | "POST") || endpoint.response != ResponseKind::Json {
        return Err(unsupported());
    }
    let kind = result_kind(&endpoint.return_type, api, error)?;

    // 路径段：字面段只接 `[A-Za-z0-9_-]`；`:<param>` 由同名实参拼接。
    let mut url = format!("\"{SCOPED_URL}");
    let mut path_params: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut segments = path.split('/');
    let mut first = true;
    for segment in segments.by_ref() {
        if first {
            first = false;
            if segment.is_empty() {
                continue; // 前导 '/'
            }
        }
        url.push('/');
        if let Some(param) = segment.strip_prefix(':') {
            let declared = endpoint
                .params
                .iter()
                .find(|candidate| candidate.name == param)
                .ok_or_else(|| unsupported())?;
            let ty = param_ty(&declared.ty).ok_or_else(|| unsupported())?;
            path_params.insert(param.to_string(), ty);
            url.push_str("\" + ");
            if ty == "int" {
                url.push_str(&format!("{param}.to_string()"));
            } else {
                url.push_str(param);
            }
            url.push_str(" + \"");
        } else if segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            url.push_str(segment);
        } else {
            return Err(unsupported());
        }
    }
    url.push('"');
    // 未进路径的实参按 JSON 载荷/查询参数传递。
    let mut params = Vec::new();
    let mut fields = Vec::new();
    for (index, param) in endpoint.params.iter().enumerate() {
        if let Some(ty) = path_params.get(&param.name) {
            params.push(format!("{} {}", param.name, ty));
            continue;
        }
        let ty = param_ty(&param.ty).ok_or_else(|| unsupported())?;
        if param.optional || param.default.is_some() {
            return Err(unsupported());
        }
        params.push(format!("{} {}", param.name, ty));
        fields.push(format!("{}: {}", param.name, param.name));
    }
    // 记录结果的字段表（同时登记类型声明）。
    let record_fields = match &kind {
        ResultKind::RecordList(record) | ResultKind::OptionalRecord(record) => {
            contracts.need_record(record, api)?;
            Some(contracts.records[record].clone())
        }
        _ => None,
    };
    let result_ty = match &kind {
        ResultKind::Scalar(ty) => (*ty).to_string(),
        // 消费单元是 AGE 包面（age-package 档）：返回位收 `[]T` 形（`List<T>` 的
        // 泛型实参位不收记录名）。
        ResultKind::TextList => "[]Str".to_string(),
        // `?T` 与 `[]T` 同拼写：受检 model 字段只收记录**列表**，`?T` 的语义用
        // 0/1 元素列表表达（`ace_source_prep` 的 `?T` 归一读同一形状）。
        ResultKind::RecordList(record) | ResultKind::OptionalRecord(record) => {
            format!("[]{record}")
        }
    };
    writeln!(source, "pub fn {name}({}) {result_ty} {{", params.join(", ")).unwrap();
    if fields.is_empty() {
        writeln!(source, "    let payload = \"{{}}\"").unwrap();
    } else {
        writeln!(source, "    let payload = json.stringify({{{}}})", fields.join(", ")).unwrap();
    }
    match (&kind, method.as_str()) {
        (ResultKind::Scalar(_) | ResultKind::TextList, "GET") => {
            writeln!(
                source,
                "    let result {result_ty} = Http.get_json({url} + \"?\" + payload)"
            )
            .unwrap();
            writeln!(source, "    return result").unwrap();
        }
        (ResultKind::Scalar(_) | ResultKind::TextList, _) => {
            writeln!(
                source,
                "    let response = Http.post_json({url}, payload)"
            )
            .unwrap();
            writeln!(source, "    let result {result_ty} = json.parse(response)").unwrap();
            writeln!(source, "    return result").unwrap();
        }
        (ResultKind::RecordList(record), method) => {
            if method == "GET" {
                writeln!(
                    source,
                    "    let data = Http.get_json({url} + \"?\" + payload)"
                )
                .unwrap();
            } else {
                writeln!(
                    source,
                    "    let response = Http.post_json({url}, payload)"
                )
                .unwrap();
                writeln!(source, "    let data = json.parse(response)").unwrap();
            }
            writeln!(source, "    let rows List = data").unwrap();
            writeln!(source, "    var out []{record} = []").unwrap();
            writeln!(source, "    for row in rows {{").unwrap();
            for (field, ty) in record_fields.as_ref().expect("record fields") {
                writeln!(source, "        let __auto_{field} {ty} = row.{field}").unwrap();
            }
            writeln!(source, "        out.push({record} {{").unwrap();
            for (field, _) in record_fields.as_ref().expect("record fields") {
                writeln!(source, "            {field}: __auto_{field}").unwrap();
            }
            writeln!(source, "        }})").unwrap();
            writeln!(source, "    }}").unwrap();
            writeln!(source, "    return out").unwrap();
        }
        (ResultKind::OptionalRecord(record), method) => {
            if method == "GET" {
                writeln!(
                    source,
                    "    let data = Http.get_json({url} + \"?\" + payload)"
                )
                .unwrap();
            } else {
                writeln!(
                    source,
                    "    let response = Http.post_json({url}, payload)"
                )
                .unwrap();
                writeln!(source, "    let data = json.parse(response)").unwrap();
            }
            let fields = record_fields.as_ref().expect("record fields");
            // `?T`：0/1 元素列表。未命中（JSON null）落空列表——受检面没有 `?T`
            // model 字段，也禁止 `try`/`catch` 体内 `return`；命中后逐字段物化。
            // 判空走**文本形**：拿对象 Dyn 与 null Dyn 直接做等值比较，在真实命中
            // 数据上运行期必触发 `DynTypeMismatch`（019 `GET /api/videos/1` 实证），
            // 而 `json.stringify(data)` 对 null 恰为 `"null"`。
            writeln!(source, "    let __auto_nil str = \"null\"").unwrap();
            // `[]T` 签名本身不触发受检面的 Auto 档（`function_has_typed_list` 只认
            // `List` 注解），函数体顶层的 `List` 绑定是必需的档位锚。
            writeln!(source, "    let __auto_anchor List = []").unwrap();
            writeln!(source, "    var out []{record} = []").unwrap();
            writeln!(source, "    if json.stringify(data) != __auto_nil {{").unwrap();
            for (field, ty) in fields {
                writeln!(source, "        let __auto_{field} {ty} = data.{field}").unwrap();
            }
            writeln!(source, "        out.push({record} {{").unwrap();
            for (field, _) in fields {
                writeln!(source, "            {field}: __auto_{field}").unwrap();
            }
            writeln!(source, "        }})").unwrap();
            writeln!(source, "    }}").unwrap();
            writeln!(source, "    return out").unwrap();
        }
    }
    writeln!(source, "}}").unwrap();
    Ok(())
}

