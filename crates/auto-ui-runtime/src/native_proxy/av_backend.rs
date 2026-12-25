//! Execute an application's declared API functions in a resident ACE/AV package.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use ace_av::age_component::ComponentFieldValue;
use ace_av::age_package::live_session::{WidgetProgram, WidgetSession};
use ace_av::age_package::ExecLimits;
use ace_av_core::CancelFlag;
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::compile_age_package_widget_runtime;
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use auto_api_contract::{
    ApiContract, ApiExtractor, ApiType, EndpointContract, ParamSource, ResponseKind,
};
use serde_json::{Map, Value};

use super::{
    error_json, parse_query, url_decode, ProxyReply, ProxyRequest, SessionHandle, SessionSpec,
};

mod host;
pub(crate) mod merged;

const TIMEOUT: Duration = Duration::from_secs(super::REQUEST_TIMEOUT_SECS);

pub(super) fn spawn(spec: &SessionSpec) -> io::Result<SessionHandle> {
    if auto_host_runtime::external_back_root().is_some() {
        return spawn_external_bridge(
            spec,
            auto_host_runtime::host_runtime::host_bridge::has_host_call,
            auto_host_runtime::host_runtime::host_bridge::call_host,
        );
    }
    let (tx, requests) = mpsc::channel::<ProxyRequest>();
    let (started, startup) = mpsc::sync_channel(1);
    let spec = spec.clone();
    let thread = std::thread::Builder::new()
        .name(format!("ace-av-backend-{}", spec.app_id))
        .stack_size(16 * 1024 * 1024)
        .spawn(move || match Backend::load(&spec.back_entry) {
            Ok(backend) => {
                if started.send(Ok(())).is_err() {
                    return;
                }
                log::info!(
                    "[ace-av-backend:{}] {} routes ready",
                    spec.app_id,
                    backend.routes.len()
                );
                for request in requests {
                    super::record_service_thread(&spec.app_id);
                    let _ = request.reply.send(backend.handle(&request));
                }
            }
            Err(error) => {
                let _ = started.send(Err(error));
            }
        })?;
    match startup.recv() {
        Ok(Ok(())) => Ok(SessionHandle {
            tx,
            join: Some(thread),
            file_access: None,
        }),
        result => {
            let _ = thread.join();
            Err(io::Error::other(match result {
                Ok(Err(error)) => error,
                _ => "ACE/AV backend worker failed during startup".to_string(),
            }))
        }
    }
}

/// Dispatch checked backend requests to host-bridge callbacks registered by an external Rust cdylib,
/// skipping ACE/AV compilation of legacy local `src/back/api.at` bodies.
pub(crate) fn spawn_external_bridge(
    spec: &SessionSpec,
    has_call: fn(&str) -> bool,
    call: fn(&str, &str) -> Result<String, String>,
) -> io::Result<SessionHandle> {
    let source = std::fs::read_to_string(&spec.back_entry)
        .map_err(|error| io::Error::other(format!("{}: {error}", spec.back_entry.display())))?;
    let module = ApiExtractor::new()
        .extract_from_source("api", source.as_str())
        .map_err(io::Error::other)?;
    let routes = ApiContract::build(&module).endpoints;
    let (tx, requests) = mpsc::channel::<ProxyRequest>();
    let app_id = spec.app_id.clone();
    let back_entry = spec.back_entry.clone();
    let thread = std::thread::Builder::new()
        .name(format!("ace-ext-backend-{app_id}"))
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let fallback = match Backend::load(&back_entry) {
                Ok(backend) => Some(backend),
                Err(err) => {
                    log::warn!(
                        "[ace-ext-backend:{app_id}] AV fallback unavailable (cdylib-only mode): {err}"
                    );
                    None
                }
            };
            log::info!(
                "[ace-ext-backend:{}] {} routes bridged (av fallback={})",
                app_id,
                routes.len(),
                fallback.is_some()
            );
            for request in requests {
                super::record_service_thread(&app_id);
                let reply = handle_external_bridge_request(
                    &routes,
                    &request,
                    has_call,
                    call,
                    fallback.as_ref(),
                );
                let _ = request.reply.send(reply);
            }
        })?;
    Ok(SessionHandle {
        tx,
        join: Some(thread),
        file_access: None,
    })
}

fn handle_external_bridge_request(
    routes: &[EndpointContract],
    request: &ProxyRequest,
    has_call: fn(&str) -> bool,
    call: fn(&str, &str) -> Result<String, String>,
    fallback: Option<&Backend>,
) -> ProxyReply {
    let (fn_name, args) = if let Some((_, route, path)) = match_route(routes, request) {
        if matches!(route.response, ResponseKind::Upload | ResponseKind::File) {
            return fallback.map_or_else(
                || ProxyReply::json(501, error_json("no in-process resource adapter")),
                |backend| backend.handle(request),
            );
        }
        match bind_request(route, request, path) {
            Ok(args) => (route.fn_name.as_str(), args),
            Err(error) => return ProxyReply::json(400, error_json(&error)),
        }
    } else if let Some(name) = request.path.strip_prefix("/api/").filter(|s| !s.is_empty() && !s.contains('/')) {
        (name, Value::Object(Map::new()))
    } else {
        return ProxyReply::json(404, error_json("unknown external backend route"));
    };
    if !has_call(fn_name) {
        if let Some(backend) = fallback {
            return backend.handle(request);
        }
        return ProxyReply::json(
            404,
            error_json(&format!("external backend has no host call for `{fn_name}`")),
        );
    }
    match call(fn_name, &args.to_string()) {
        Ok(response) => ProxyReply::json(200, response),
        Err(error) => ProxyReply::json(500, error_json(&error)),
    }
}

fn backend_limits() -> ExecLimits {
    ExecLimits {
        max_steps: 60_000_000,
        wall: TIMEOUT,
        ..ExecLimits::default()
    }
}

struct Backend {
    routes: Vec<EndpointContract>,
    session: WidgetSession,
    limits: ExecLimits,
    host: host::Host,
}

const ENTRY: &str = "back::api";

impl Backend {
    fn load(api: &Path) -> Result<Self, String> {
        let source =
            std::fs::read_to_string(api).map_err(|error| format!("{}: {error}", api.display()))?;
        let module = ApiExtractor::new().extract_from_source("api", source.as_str())?;
        let routes = ApiContract::build(&module).endpoints;
        let has_upload = routes.iter().any(|route| route.response == ResponseKind::Upload);
        let has_file = routes.iter().any(|route| route.response == ResponseKind::File);
        if has_upload && module.types.iter().any(|ty| {
            matches!(ty.name.as_str(), "UploadRequest" | "UploadSession" | "UploadReceipt")
        }) {
            return Err("ACE/AV upload routes must use standard resource types".into());
        }
        let mut used_host_operations = BTreeSet::new();
        let cleaned = strip_stream_declarations(&strip_api_attributes(&source), &routes);
        let mut entry = host::adapt(&cleaned, &mut used_host_operations, has_upload, has_file)?;
        entry.push_str(
            "\nwidget BackendDispatch {\n    model { var response str = \"null\" }\n    msg {\n",
        );
        for (index, route) in routes.iter().enumerate() {
            if route.response == ResponseKind::Stream {
                continue;
            }
            writeln!(entry, "        Route{index}(str)").unwrap();
        }
        entry.push_str("    }\n    on {\n");
        for (index, route) in routes.iter().enumerate() {
            if route.response == ResponseKind::Stream {
                continue;
            }
            write_handler(&mut entry, index, route, &module.types)?;
        }
        entry.push_str("    }\n    view { text \"\" {} }\n}\n");
        let parent = api
            .parent()
            .ok_or("backend entry must have a parent directory")?;
        let mut siblings = std::fs::read_dir(parent)
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        siblings.sort_by_key(|entry| entry.file_name());
        let mut sibling_units = Vec::new();
        for sibling in siblings {
            let path = sibling.path();
            if path == api || path.extension().and_then(|ext| ext.to_str()) != Some("at") {
                continue;
            }
            let name = path
                .file_stem()
                .and_then(|name| name.to_str())
                .ok_or("non-UTF-8 backend module name")?
                .to_string();
            let source = std::fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let adapted = host::adapt(&source, &mut used_host_operations, has_upload, has_file)?;
            sibling_units.push((name, adapted));
        }
        let shared_types = extract_shared_api_types(&mut entry, &mut sibling_units);
        let mut units = vec![unit("api", entry)];
        for (name, adapted) in sibling_units {
            units.push(unit(&name, adapted));
        }
        if let Some(types_src) = shared_types {
            units.push(unit("types", types_src));
        }
        for namespace in ["http", "fs"] {
            let exists = units.iter().any(|unit| unit.id == namespace);
            if let Some(source) = host::legacy_module(namespace, exists, &mut used_host_operations) {
                units.push(unit(namespace, source));
            }
        }
        if !used_host_operations.is_empty() {
            units.push(unit(host::MODULE, host::bindings(&used_host_operations)));
        }
        let compiled = compile_age_package_widget_runtime(
            &units,
            ENTRY,
            LegacyWidgetAlias::Accept,
            &[PACKAGES_CAPABILITY.into()],
        )
        .map_err(|diagnostics| format!("ACE/AV backend {}: {diagnostics:?}", api.display()))?;
        let program = WidgetProgram::prepare(&compiled, ENTRY)?;
        let limits = backend_limits();
        let host = host::Host::default();
        let startup = Arc::new(Mutex::new(host.for_request()));
        let session = program.open_with_http_worker_and_host(
            1,
            0,
            &limits,
            startup,
            crate::ui::ace_widget_host::UiWidgetHostProvider::shared(),
            TIMEOUT,
        )?;
        Ok(Self {
            routes,
            session,
            limits,
            host,
        })
    }

    fn handle(&self, request: &ProxyRequest) -> ProxyReply {
        let Some((index, route, path)) = match_route(&self.routes, request) else {
            return ProxyReply::json(404, error_json("unknown backend route"));
        };
        if route.response == ResponseKind::Stream {
            return ProxyReply::json(
                501,
                error_json("SSE stream is not supported on in-process AV backend"),
            );
        }
        let mut args = match bind_request(route, request, path) {
            Ok(args) => args,
            Err(error) => return ProxyReply::json(400, error_json(&error)),
        };
        // Bind resource handles and asynchronous work to this request. Only
        // the checked backend's terminal sessions survive between requests.
        let request_host = Arc::new(Mutex::new(self.host.for_request()));
        let upload = route.params.iter().find(|param| param.source == ParamSource::Upload);
        if let Some(param) = upload {
            let handle = match request_host.lock().unwrap().begin_upload(request) {
                Ok(handle) => handle,
                Err(error) => return ProxyReply::json(500, error_json(&error)),
            };
            args.as_object_mut()
                .expect("bound arguments are a JSON object")
                .insert(param.name.clone(), handle.into());
        }
        if route.response == ResponseKind::File {
            if let Err(error) = request_host.lock().unwrap().files.begin() {
                return ProxyReply::json(500, error_json(&error));
            }
        }
        let result = self
            .session
            .with_http_worker(
                // Each request owns its jobs, so timed-out requests do not
                // leave stale completions in the resident backend.
                request_host.clone(),
                Arc::new(CancelFlag::default()),
                TIMEOUT,
                || {
                    self.session.dispatch(
                        &format!("Route{index}"),
                        &[ComponentFieldValue::Str(args.to_string())],
                        &self.limits,
                    )
                },
            )
            .and_then(|()| {
                self.session
                    .scalar_states()?
                    .into_iter()
                    .find_map(|(name, value)| match value {
                        ComponentFieldValue::Str(text) if name == "response" => Some(text),
                        _ => None,
                    })
                    .ok_or_else(|| "ACE/AV backend produced no response".to_string())
            });
        if upload.is_some() {
            return match request_host.lock().unwrap().finish_upload(result) {
                Ok(reply) => reply,
                Err(error) => ProxyReply::json(500, error_json(&error)),
            };
        }
        if route.response == ResponseKind::File {
            let descriptor = request_host.lock().unwrap().files.finish(result);
            return match descriptor.and_then(|descriptor| host::serve_file(descriptor, request)) {
                Ok(reply) => ProxyReply::File(reply),
                Err(error) => ProxyReply::json(500, error_json(&error)),
            };
        }
        match result {
            Ok(response) => ProxyReply::json(200, response),
            Err(error) => ProxyReply::json(500, error_json(&error)),
        }
    }
}

fn unit(id: &str, source: String) -> PackageModuleInput {
    let source = crate::ui::ace_source_prep::normalize_package_text_surface(&source);
    PackageModuleInput {
        package: "back".into(),
        version: "1".into(),
        id: id.into(),
        source,
        provider: None,
    }
}

fn strip_api_attributes(source: &str) -> String {
    static ATTRIBUTES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?m)^[\t ]*#\[api(?:\([\s\S]*?\))?\][\t ]*"#).unwrap()
    });
    ATTRIBUTES.replace_all(source, "").into_owned()
}

fn strip_stream_declarations(source: &str, routes: &[EndpointContract]) -> String {
    let stream_names: BTreeSet<&str> = routes
        .iter()
        .filter(|route| route.response == ResponseKind::Stream)
        .map(|route| route.fn_name.as_str())
        .collect();
    if stream_names.is_empty() {
        return source.to_string();
    }
    let stream_tags: BTreeSet<String> = routes
        .iter()
        .filter(|route| route.response == ResponseKind::Stream)
        .filter_map(|route| {
            let decl = route.response_decl.trim().trim_start_matches('~').trim();
            // ApiExtractor normalizes ~Stream<T> to Future<Stream<T>>.
            let decl = decl
                .strip_prefix("Future<")
                .and_then(|inner| inner.strip_suffix('>'))
                .map(str::trim)
                .unwrap_or(decl);
            decl.strip_prefix("Stream<")
                .and_then(|rest| rest.strip_suffix('>'))
                .map(|inner| inner.trim().to_string())
        })
        .collect();
    let mut out = String::with_capacity(source.len());
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        let is_stream_fn = ["pub fn ", "fn "]
            .iter()
            .filter_map(|prefix| trimmed.strip_prefix(prefix))
            .any(|rest| {
                let name = rest
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                stream_names.contains(name)
            });
        let is_stream_tag = ["pub tag ", "tag "]
            .iter()
            .filter_map(|prefix| trimmed.strip_prefix(prefix))
            .any(|rest| {
                let name = rest
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                stream_tags.contains(name)
            });
        if is_stream_fn || is_stream_tag {
            let mut depth: i32 = 0;
            let mut seen_open = false;
            for ch in line.chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        seen_open = true;
                    }
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            while !seen_open || depth > 0 {
                let Some(next) = lines.next() else {
                    break;
                };
                for ch in next.chars() {
                    match ch {
                        '{' => {
                            depth += 1;
                            seen_open = true;
                        }
                        '}' => depth -= 1,
                        _ => {}
                    }
                }
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Break `api <-> sibling` module cycles when a sibling unit (e.g., `db.at`) imports
/// record types declared in `api.at` via `use api: TypeA, TypeB`: move those shared
/// record declarations into a separate `types` module and import them in both units.
fn extract_shared_api_types(
    api_source: &mut String,
    siblings: &mut [(String, String)],
) -> Option<String> {
    if siblings.iter().any(|(name, _)| name == "types") {
        return None;
    }
    let mut shared_names = BTreeSet::new();
    for (_, src) in siblings.iter() {
        for line in src.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("use api:") {
                for item in rest.split(',') {
                    let name = item.trim();
                    if !name.is_empty() {
                        shared_names.insert(name.to_string());
                    }
                }
            }
        }
    }
    if shared_names.is_empty() {
        return None;
    }
    let mut moved_names = BTreeSet::new();
    let mut moved_blocks = Vec::new();
    let mut kept_lines = Vec::new();
    let mut lines = api_source.lines().peekable();
    while let Some(line) = lines.next() {
        let t = line.trim_start();
        let type_name = t
            .strip_prefix("pub type ")
            .or_else(|| t.strip_prefix("type "))
            .and_then(|rest| {
                rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
            })
            .filter(|name| shared_names.contains(*name))
            .map(str::to_string);
        if let Some(name) = type_name {
            moved_names.insert(name);
            let mut block = Vec::new();
            block.push(if t.starts_with("pub type ") {
                line.to_string()
            } else {
                line.replacen("type ", "pub type ", 1)
            });
            let mut depth = 0i32;
            let mut seen_open = false;
            for ch in line.chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        seen_open = true;
                    }
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            while !seen_open || depth > 0 {
                let Some(next) = lines.next() else {
                    break;
                };
                block.push(next.to_string());
                for ch in next.chars() {
                    match ch {
                        '{' => {
                            depth += 1;
                            seen_open = true;
                        }
                        '}' => depth -= 1,
                        _ => {}
                    }
                }
            }
            moved_blocks.push(block.join("\n"));
            continue;
        }
        kept_lines.push(line.to_string());
    }
    if moved_blocks.is_empty() {
        return None;
    }
    let import_line = format!(
        "use types: {}",
        moved_names.iter().cloned().collect::<Vec<_>>().join(", ")
    );
    let mut new_api = String::with_capacity(api_source.len() + import_line.len() + 2);
    new_api.push_str(&import_line);
    new_api.push('\n');
    new_api.push_str(&kept_lines.join("\n"));
    new_api.push('\n');
    *api_source = new_api;

    for (_, src) in siblings.iter_mut() {
        let mut updated = Vec::new();
        for line in src.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("use api:") {
                let mut types_part = Vec::new();
                let mut api_part = Vec::new();
                for item in rest.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if moved_names.contains(item) {
                        types_part.push(item);
                    } else {
                        api_part.push(item);
                    }
                }
                if !types_part.is_empty() {
                    updated.push(format!("use types: {}", types_part.join(", ")));
                }
                if !api_part.is_empty() {
                    updated.push(format!("use api: {}", api_part.join(", ")));
                }
            } else {
                updated.push(line.to_string());
            }
        }
        *src = updated.join("\n") + "\n";
    }
    Some(moved_blocks.join("\n\n") + "\n")
}

fn write_handler(
    output: &mut String,
    index: usize,
    route: &EndpointContract,
    types: &[ApiType],
) -> Result<(), String> {
    let upload = route.response == ResponseKind::Upload;
    if !upload && route.params.iter().any(|param| param.source == ParamSource::Upload) {
        return Err(format!("ACE/AV upload requires UploadReceipt for {}", route.path));
    }
    if !matches!(route.response, ResponseKind::Json | ResponseKind::Void | ResponseKind::Upload | ResponseKind::File) {
        return Err(format!(
            "ACE/AV backend does not support {:?} for {}",
            route.response, route.path
        ));
    }
    if route.response == ResponseKind::File && !matches!(route.method.as_str(), "GET" | "HEAD") {
        return Err(format!("ACE/AV file responses require GET/HEAD for {}", route.path));
    }
    writeln!(output, "        .Route{index}(payload) -> {{").unwrap();
    // The JSON transport lets the same wrapper accept a named argument object for either topology.
    if !route.params.is_empty() {
        writeln!(output, "            let input = json.parse(payload)").unwrap();
    }
    let args = if upload {
        let mut wire = route.clone();
        let uploads: Vec<_> = wire.params.iter().enumerate()
            .filter(|(_, param)| param.source == ParamSource::Upload)
            .map(|(index, _)| index)
            .collect();
        let [index] = uploads.as_slice() else {
            return Err(format!("ACE/AV upload requires one UploadRequest for {}", route.path));
        };
        if !matches!(route.method.as_str(), "POST" | "PUT") || wire.params.iter().any(|param|
            matches!(param.source, ParamSource::Body | ParamSource::WholeBody | ParamSource::Meta)
        ) {
            return Err(format!("ACE/AV upload requires POST/PUT and path or query arguments for {}", route.path));
        }
        let request = &mut wire.params[*index];
        request.declared_ty = "int".into();
        let mut args = crate::ui::ace_back_api::decode_backend_args(output, &wire, types)?;
        args[*index] = format!("{} {{ handle: {} }}", host::UPLOAD_REQUEST, args[*index]);
        args.join(", ")
    } else {
        crate::ui::ace_back_api::decode_backend_args(output, route, types)?.join(", ")
    };
    let wait = if route.is_async { ".wait" } else { "" };
    let call = format!("{}({args}){wait}", route.fn_name);
    if upload {
        writeln!(
            output,
            "            let receipt = {call}\n            .response = json.stringify(receipt.handle)"
        )
        .unwrap();
    } else if route.response == ResponseKind::File {
        writeln!(
            output,
            "            let file = {call}\n            .response = json.stringify(file.handle)"
        )
        .unwrap();
    } else if route.response == ResponseKind::Void {
        writeln!(
            output,
            "            {call}\n            .response = \"null\""
        )
        .unwrap();
    } else if let Some(fields) = crate::ui::ace_back_api::optional_response_fields(route, types)? {
        // Project a present record through the checked field reads. Passing
        // the Option itself to json.stringify would serialize a variant.
        writeln!(output, "            let optional_result = {call}").unwrap();
        writeln!(output, "            if optional_result != None {{").unwrap();
        writeln!(
            output,
            "                .response = json.stringify({{{fields}}})"
        )
        .unwrap();
        output.push_str(
            "            } else {\n                .response = \"null\"\n            }\n",
        );
    } else {
        writeln!(output, "            .response = json.stringify({call})").unwrap();
    }
    output.push_str("        }\n");
    Ok(())
}

fn match_route<'a>(
    routes: &'a [EndpointContract],
    request: &ProxyRequest,
) -> Option<(usize, &'a EndpointContract, Map<String, Value>)> {
    let find = |matches_method: &dyn Fn(&EndpointContract) -> bool| {
        routes.iter().enumerate().find_map(|(index, route)| {
            matches_method(route)
                .then(|| match_path(&route.path, &request.path))
                .flatten()
                .map(|path| (index, route, path))
        })
    };
    find(&|route| route.method.eq_ignore_ascii_case(&request.method)).or_else(|| {
        if !request.method.eq_ignore_ascii_case("HEAD") {
            return None;
        }
        find(&|route| route.response == ResponseKind::File && route.method == "GET")
    })
}

fn match_path(pattern: &str, path: &str) -> Option<Map<String, Value>> {
    let mut params = Map::new();
    let mut path = path.split('/');
    for segment in pattern.split('/') {
        let actual = path.next()?;
        if let Some(name) = segment
            .strip_prefix('{')
            .and_then(|name| name.strip_suffix('}'))
            .or_else(|| segment.strip_prefix(':'))
        {
            if actual.is_empty() {
                return None;
            }
            params.insert(name.to_owned(), Value::String(url_decode(actual)));
        } else if segment != actual {
            return None;
        }
    }
    path.next().is_none().then_some(params)
}

fn bind_request(
    route: &EndpointContract,
    request: &ProxyRequest,
    path: Map<String, Value>,
) -> Result<Value, String> {
    use auto_api_contract::ParamKind;
    let body: Value = if request.body.is_empty() || route.response == ResponseKind::Upload {
        Value::Null
    } else {
        serde_json::from_slice(&request.body).map_err(|error| error.to_string())?
    };
    let query = parse_query(&request.query);
    let mut args = Map::new();
    for param in &route.params {
        if param.source == ParamSource::Upload {
            continue;
        }
        let wire_value = match param.source {
            ParamSource::Path => path.get(&param.name).and_then(Value::as_str),
            ParamSource::Query => query.get(&param.name).map(String::as_str),
            _ => None,
        };
        let value = if let Some(text) = wire_value {
            let kind = match &param.kind {
                ParamKind::Optional(inner) => inner.as_ref(),
                kind => kind,
            };
            if *kind == ParamKind::Str {
                Some(Value::String(text.to_string()))
            } else {
                Some(
                    serde_json::from_str(text)
                        .map_err(|_| format!("invalid argument `{}`", param.name))?,
                )
            }
        } else {
            match param.source {
                ParamSource::Body => body.get(&param.name).cloned(),
                ParamSource::WholeBody => body
                    .get(&param.name)
                    .cloned()
                    .or_else(|| (!body.is_null()).then(|| body.clone())),
                ParamSource::Meta => query
                    .get(&param.name)
                    .map(|value| Value::String(value.clone()))
                    .or_else(|| body.get(&param.name).cloned())
                    .or_else(|| {
                        let kind = match &param.kind {
                            ParamKind::Optional(inner) => inner.as_ref(),
                            kind => kind,
                        };
                        Some(if *kind == ParamKind::Str {
                            Value::String("{}".to_string())
                        } else {
                            Value::Object(Map::new())
                        })
                    }),
                _ => None,
            }
        };
        match value {
            Some(value) => args.insert(param.name.clone(), value),
            None if param.required => return Err(format!("missing argument `{}`", param.name)),
            None => args.insert(param.name.clone(), Value::Null),
        };
    }
    Ok(Value::Object(args))
}

#[cfg(test)]
mod m6_daily_tests {
    use super::*;

    #[test]
    fn m6_daily_av_backend_limits_match_workspace_search() {
        let limits = backend_limits();
        assert!(limits.max_steps >= 60_000_000);
        assert_eq!(limits.wall, TIMEOUT);
    }
}
