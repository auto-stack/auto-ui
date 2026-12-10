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
use ace_av_core::http_client::HttpProvider;
use ace_av_core::CancelFlag;
use ace_core::source::age_h0::LegacyWidgetAlias;
use ace_core::source::age_package::compile_age_package_widget_runtime;
use ace_core::source::packages::{PackageModuleInput, PACKAGES_CAPABILITY};
use auto_lang_core::api::{
    ApiContract, ApiExtractor, ApiType, EndpointContract, ParamSource, ResponseKind,
};
use serde_json::{Map, Value};

use super::{
    error_json, parse_query, url_decode, ProxyReply, ProxyRequest, SessionHandle, SessionSpec,
};

mod host;

const TIMEOUT: Duration = Duration::from_secs(super::REQUEST_TIMEOUT_SECS);

pub(super) fn spawn(spec: &SessionSpec) -> io::Result<SessionHandle> {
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

struct Backend {
    routes: Vec<EndpointContract>,
    session: WidgetSession,
    limits: ExecLimits,
    host: Arc<Mutex<dyn HttpProvider>>,
}

const ENTRY: &str = "back::api";

impl Backend {
    fn load(api: &Path) -> Result<Self, String> {
        let source =
            std::fs::read_to_string(api).map_err(|error| format!("{}: {error}", api.display()))?;
        let ast = auto_lang_core::Parser::from(source.as_str())
            .parse()
            .map_err(|error| error.to_string())?;
        let module = ApiExtractor::new().extract("api", &ast.stmts);
        let routes = ApiContract::build(&module).endpoints;
        let mut used_host_operations = BTreeSet::new();
        let mut entry = host::adapt(&strip_api_attributes(&source), &mut used_host_operations)?;
        entry.push_str(
            "\nwidget BackendDispatch {\n    model { var response str = \"null\" }\n    msg {\n",
        );
        for index in 0..routes.len() {
            writeln!(entry, "        Route{index}(str)").unwrap();
        }
        entry.push_str("    }\n    on {\n");
        for (index, route) in routes.iter().enumerate() {
            write_handler(&mut entry, index, route, &module.types)?;
        }
        entry.push_str("    }\n    view { text \"\" {} }\n}\n");
        let mut units = vec![unit("api", entry)];
        let parent = api
            .parent()
            .ok_or("backend entry must have a parent directory")?;
        let mut siblings = std::fs::read_dir(parent)
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        siblings.sort_by_key(|entry| entry.file_name());
        for sibling in siblings {
            let path = sibling.path();
            if path == api || path.extension().and_then(|ext| ext.to_str()) != Some("at") {
                continue;
            }
            let name = path
                .file_stem()
                .and_then(|name| name.to_str())
                .ok_or("non-UTF-8 backend module name")?;
            let source = std::fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            units.push(unit(name, host::adapt(&source, &mut used_host_operations)?));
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
        let limits = ExecLimits::default();
        let host: Arc<Mutex<dyn HttpProvider>> = Arc::new(Mutex::new(host::Host::default()));
        let session = program.open_with_http_worker_and_host(
            1,
            0,
            &limits,
            host.clone(),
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
        let matched = self.routes.iter().enumerate().find_map(|(index, route)| {
            route
                .method
                .eq_ignore_ascii_case(&request.method)
                .then(|| match_path(&route.path, &request.path))
                .flatten()
                .map(|path| (index, route, path))
        });
        let Some((index, route, path)) = matched else {
            return ProxyReply::json(404, error_json("unknown backend route"));
        };
        let args = match bind_request(route, request, path) {
            Ok(args) => args,
            Err(error) => return ProxyReply::json(400, error_json(&error)),
        };
        let result = self
            .session
            .with_http_worker(
                self.host.clone(),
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

fn write_handler(
    output: &mut String,
    index: usize,
    route: &EndpointContract,
    types: &[ApiType],
) -> Result<(), String> {
    if !matches!(route.response, ResponseKind::Json | ResponseKind::Void) {
        return Err(format!(
            "ACE/AV backend does not support {:?} for {}",
            route.response, route.path
        ));
    }
    writeln!(output, "        .Route{index}(payload) -> {{").unwrap();
    // The JSON transport lets the same wrapper accept a named argument object for either topology.
    if !route.params.is_empty() {
        writeln!(output, "            let input = json.parse(payload)").unwrap();
    }
    let args = crate::ui::ace_back_api::decode_backend_args(output, route, types)?.join(", ");
    let wait = if route.is_async { ".wait" } else { "" };
    let call = format!("{}({args}){wait}", route.fn_name);
    if route.response == ResponseKind::Void {
        writeln!(
            output,
            "            {call}\n            .response = \"null\""
        )
        .unwrap();
    } else {
        writeln!(output, "            .response = json.stringify({call})").unwrap();
    }
    output.push_str("        }\n");
    Ok(())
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
    use auto_lang_core::api::ParamKind;
    let body: Value = if request.body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&request.body).map_err(|error| error.to_string())?
    };
    let query = parse_query(&request.query);
    let mut args = Map::new();
    for param in &route.params {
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
                ParamSource::Meta => Some(Value::Object(Map::new())),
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
