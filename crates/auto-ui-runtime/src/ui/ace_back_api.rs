//! Bind declared backend functions to the checked widget HTTP lane.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use ace_core::source::packages::PackageModuleInput;
use auto_lang_core::api::{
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

pub(super) fn append_contract(
    app_at: &Path,
    units: &mut Vec<PackageModuleInput>,
    target: BackendTarget,
) -> Result<Option<PathBuf>, String> {
    let mut names = BTreeSet::new();
    for unit in units.iter() {
        if unit.source.contains("back.api") {
            // A routed consumer may import both an endpoint and a package
            // Store. Read its imports in the same scope as route admission.
            // Recoverable page diagnostics remain with the page compiler.
            let Ok(syntax) = super::ace_route::route_syntax(unit, units) else {
                continue;
            };
            for import in syntax.imports {
                if let [package, module, name] = import.path.as_slice() {
                    if package == PACKAGE
                        && module == MODULE
                        && (import.reexport || syntax.referenced.contains(import.bound_name()))
                    {
                        names.insert(name.clone());
                    }
                }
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
    let source = std::fs::read_to_string(&path).map_err(|err| error(err.to_string()))?;
    let ast = auto_lang_core::Parser::from(source.as_str())
        .parse()
        .map_err(|err| error(err.to_string()))?;
    let api = ApiExtractor::new().extract(MODULE, &ast.stmts);
    let contract = ApiContract::build(&api);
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
    write_records(&mut bindings, &api.types, records).map_err(&error)?;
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
) -> Result<(), String> {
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
    Ok(())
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
            JsonType::List(inner)
                if !matches!(
                    inner.as_ref(),
                    JsonType::Int | JsonType::Bool | JsonType::Text
                ) =>
            {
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
    // PLAN-1134（T-02/T-03）：服务端声明 `T`、`~T` 或 `Future<T>` 都生成
    // **同一个单层 `~T`** UI 客户端（调用方 `.await`；旧 parser 把 `~T` 记成
    // `Future<T>` 拼写）。
    let trimmed = endpoint.response_decl.trim();
    let response_decl = if let Some(rest) = trimmed.strip_prefix('~') {
        rest.trim()
    } else if let Some(inner) = trimmed
        .strip_prefix("Future<")
        .and_then(|rest| rest.strip_suffix('>'))
    {
        inner.trim()
    } else {
        trimmed
    };
    if !identifier(name)
        || !matches!(method, "GET" | "POST" | "DELETE")
        || endpoint.response != ResponseKind::Json
    {
        return Err(unsupported());
    }
    let mut params = Vec::new();
    let mut fields = Vec::new();
    for (index, param) in endpoint.params.iter().enumerate() {
        // PLAN-1134（T-03）：结构化请求体——记录形参按**它自己的类型**进客户端
        // 签名，JSON 体按服务端绑定器的既约形状 `{ <param>: <record> }` 投递
        // （后端 `bind_api_args_by_name` 按形参名取值，不认"整个体就是记录"）。
        // 嵌套可选/递归记录仍由 `record_fields` 具名拒；路径位记录不成形。
        if let Some(JsonType::Record(name)) = JsonType::parse(&param.declared_ty, types)
            .filter(|_| param.source == ParamSource::Body && param.required)
        {
            request_record_is_finite(types, &name, &mut Vec::new()).map_err(|_| unsupported())?;
            params.push(format!("arg{index} {name}"));
            records.insert(name.clone());
        } else {
            let ty = match (param.declared_ty.as_str(), param.required, param.source) {
                ("int" | "i32", true, ParamSource::Path | ParamSource::Query | ParamSource::Body) => {
                    "int"
                }
                ("str" | "String", true, ParamSource::Query | ParamSource::Body) => "str",
                ("bool", true, ParamSource::Query | ParamSource::Body) => "bool",
                _ => return Err(unsupported()),
            };
            params.push(format!("arg{index} {ty}"));
        }
        if param.source != ParamSource::Path {
            if !identifier(&param.name) {
                return Err(unsupported());
            }
            fields.push(format!("{}: arg{index}", param.name));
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
            path.push(format!("arg{index}.to_string()"));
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
    let result = JsonType::parse(response_decl, types).ok_or_else(unsupported)?;
    result.record_names(records);
    if method != "POST" {
        literal.push('?');
    }
    if !literal.is_empty() {
        path.push(format!("{literal:?}"));
    }
    let path = path.join(" + ");
    let params = params.join(", ");
    let fields = fields.join(", ");
    // PLAN-1134（T-02）：UI 客户端声明 `~T`——调用方显式 `.await`，服务内部
    // 用原始声明类型。运行时值仍在客户端体内由 `Http` 车道挂起/续跑产出。
    writeln!(
        source,
        "pub fn {name}({params}) ~{} {{",
        result.spelling()
    )
    .unwrap();
    writeln!(source, "    let url = {path}").unwrap();
    if fields.is_empty() {
        writeln!(source, "    let payload = \"{{}}\"").unwrap();
    } else {
        writeln!(source, "    let payload = json.stringify({{{fields}}})").unwrap();
    }
    match method {
        "GET" => writeln!(source, "    let wire = Http.get_json(url + payload)").unwrap(),
        "POST" => writeln!(
            source,
            "    let wire = json.parse(Http.post_json(url, payload))"
        )
        .unwrap(),
        "DELETE" => writeln!(
            source,
            "    let wire = json.parse(Http.delete(url + payload))"
        )
        .unwrap(),
        _ => unreachable!(),
    };
    let mut decoder = JsonDecoder {
        records: types,
        next_local: 0,
    };
    if let JsonType::Optional(inner) = result {
        writeln!(source, "    if wire == nil {{ return None }}").unwrap();
        let value = decoder.decode(source, &inner, "wire", "    ", &mut Vec::new())?;
        writeln!(source, "    return Some({value})\n}}").unwrap();
    } else {
        let value = decoder.decode(source, &result, "wire", "    ", &mut Vec::new())?;
        writeln!(source, "    return {value}\n}}").unwrap();
    }
    Ok(())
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
        let consumer = "use back.api: snap\nwidget Probe {\n    view {\n        text \"x\" {\n        }\n    }\n    on {\n        .Go -> {\n            let v = snap().await\n        }\n    }\n}\n";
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
        let consumer = "use back.api: query_window, Query\nwidget Probe {\n    view {\n        text \"x\" {\n        }\n    }\n    on {\n        .Go -> {\n            let r = query_window(Query { start: 0, limit: 10 }).await\n        }\n    }\n}\n";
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

    /// 记录形参与标量形参可以并存（都按形参名进体）；递归记录仍具名拒。
    #[test]
    fn recursive_record_shapes_stay_rejected() {
        let api = concat!(
            "pub type Node { name str, next Node }\n",
            "#[api(method = \"POST\", path = \"/api/node\")]\n",
            "pub fn save(n Node) int {\n    return 1\n}\n",
        );
        let error = project(api, "use back.api: save, Node\nwidget Probe {\n    view {\n        text \"x\" {\n        }\n    }\n    on {\n        .Go -> {\n            let r = save(Node { name: \"a\", next: .seed }).await\n        }\n    }\n}\n")
            .expect_err("a recursive record stays unsupported");
        assert!(
            error.contains("unsupported") || error.contains("recursive") || error.contains("source."),
            "{error}"
        );
    }
}
