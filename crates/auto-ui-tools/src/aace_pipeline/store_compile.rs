//! Native Rust AACE Store host compiler and dispatch boundary emitter.
//!
//! Direct Rust port of:
//! - `auto-ui/scripts/aace_store_compile.py`
//! - `auto-lang/scripts/aace_store_dispatch.py`

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use auto_host_runtime::aace_cli::ValidatedAaceSdk;
use regex::Regex;
use serde_json::{json, Value};

use crate::aace_desktop::AaceDesktopBackend;
use crate::aace_pipeline::app_ir::partition_units;
use crate::aace_pipeline::frontend::parse_store_modules_parallel;
use crate::aace_pipeline::sdk_compile::{
    archive_libs, compile_units_parallel, emit_vm_module, PartitionUnit, LINUX_AAC_TRAP_RS,
};
use crate::aace_pipeline::store_ir::{StoreFunction, StoreProgram};
use crate::aace_pipeline::{
    rust_quote, sha256_bytes_hex, sha256_file_hex, write_json_pretty, TPL_EDITOR_ANCHOR_RS,
    TPL_EDITOR_BRIDGE_RS, TPL_EDITOR_OUTLINE_RS, TPL_STORE_HOST_RS,
};

fn format_call(
    fn_def: &StoreFunction,
    args: &[String],
    units: &HashMap<String, (usize, usize)>,
    backend: AaceDesktopBackend,
) -> String {
    let (unit, entry) = units[&fn_def.symbol];
    let params = args.join(", ");
    if backend == AaceDesktopBackend::Aav {
        format!("vm::run_abc({unit}, {entry}, &[{params}])")
    } else {
        format!("abc{unit}::{}({params})", fn_def.symbol)
    }
}

fn emit_query_methods(
    p: &StoreProgram,
    units: &HashMap<String, (usize, usize)>,
    backend: AaceDesktopBackend,
) -> String {
    let mut methods = Vec::new();
    for f in &p.functions {
        if f.handler || f.result == "unit" || f.module.starts_with("back.") {
            continue;
        }
        let args: Vec<String> = vec!["arg(values.next().unwrap())".to_owned(); f.params.len()];
        let invoke = format_call(f, &args, units, backend);
        methods.push(format!(
            r#"
    #[allow(dead_code, unused_mut, unused_variables)]
    fn query_{sym}(&self, args: Vec<V>) -> V {{
        if args.len() != {argc} {{ return V::Null; }}
        let _ck = ("{sym}", serde_json::to_string(&args).unwrap_or_default());
        if let Some(hit) = self.query_cache.borrow().get(&_ck) {{ return hit.clone(); }}
        let mut values = args.into_iter();
        heap(|a| a.load(&self.model, &self.db));
        let id = {invoke};
        let _out = heap(|a| {{
            let frame = std::mem::take(a);
            if frame.failed {{ V::Null }} else {{ frame.get(id).cloned().unwrap_or_default() }}
        }});
        self.query_cache.borrow_mut().insert(_ck, _out.clone());
        _out
    }}"#,
            sym = f.symbol,
            argc = args.len(),
        ));
    }
    methods.join("\n")
}

fn emit_route_code(
    p: &StoreProgram,
    units: &HashMap<String, (usize, usize)>,
    backend: AaceDesktopBackend,
) -> Result<(String, String, String, String), String> {
    if p.routes.is_empty() {
        return Ok((
            "impl Arena {\n    fn route_param(&self, _: &str) -> Option<String> { None }\n}"
                .to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ));
    }
    let re_route = Regex::new(r"^/(?:(?::?[a-zA-Z0-9_-]+/)*:?[a-zA-Z0-9_-]+)?$").unwrap();
    let re_param = Regex::new(r":([a-zA-Z0-9_-]+)").unwrap();
    let mut table = Vec::new();
    let mut init_order: Vec<String> = Vec::new();
    let mut init_map: HashMap<String, String> = HashMap::new();
    let mut seen_shapes: HashSet<String> = HashSet::new();

    for (path, module) in &p.routes {
        if !re_route.is_match(path) {
            return Err(format!("aace.store_dispatch/unsupported route {path:?}"));
        }
        let shape = re_param.replace_all(path, ":").into_owned();
        if !seen_shapes.insert(shape) {
            return Err(format!("aace.store_dispatch/ambiguous route {path:?}"));
        }
        let mut keys = HashSet::new();
        for caps in re_param.captures_iter(path) {
            if !keys.insert(caps[1].to_owned()) {
                return Err(format!(
                    "aace.store_dispatch/duplicate parameter in {path:?}"
                ));
            }
        }
        let target = rust_quote(module);
        table.push(format!("({}, {target})", rust_quote(path)));
        let init_body = if let Some(&fi) = p.names.get(&(module.clone(), "Init".to_owned())) {
            let fn_def = &p.functions[fi];
            if !fn_def.params.is_empty() {
                return Err(format!(
                    "aace.store_dispatch/page {module} Init requires arguments"
                ));
            }
            format!("{};", format_call(fn_def, &[], units, backend))
        } else {
            String::new()
        };
        if !init_map.contains_key(&target) {
            init_order.push(target.clone());
        }
        init_map.insert(target, init_body);
    }
    if !seen_shapes.contains("/") {
        return Err("aace.store_dispatch/missing root route".to_owned());
    }

    let support = r#"
fn resolve_route(path: &str) -> Option<(&'static str, V)> {
    const ROUTES: &[(&str,&str)] = &[__ROUTES__];
    'route: for &(pattern, module) in ROUTES {
        let mut parts = path.split('/');
        let mut args = json!({});
        for segment in pattern.split('/') {
            let Some(part) = parts.next() else { continue 'route; };
            if let Some(param) = segment.strip_prefix(':') {
                if part.is_empty() { continue 'route; }
                args[param] = V::String(part.to_owned());
            } else if part != segment {
                continue 'route;
            }
        }
        if parts.next().is_none() { return Some((module, args)); }
    }
    None
}
impl Arena {
    fn route_param(&self, key: &str) -> Option<String> {
        resolve_route(&self.route)?.1[key].as_str().map(str::to_owned)
    }
}
"#
    .replace("__ROUTES__", &table.join(","));

    let begin = "let mut next_route = self.route.clone();\n        heap(|a| a.route = next_route.clone());"
        .to_owned();

    let init_arms: String = init_order
        .iter()
        .map(|target| format!("{target} => {{ {} }},", init_map[target]))
        .collect::<Vec<_>>()
        .join("\n");

    let dispatch = r#"
            let mut mount = _initial;
            let mut redirects = 0;
            loop {
                // Switching parameters inside a mounted page is an update.
                // Its handler refreshes the contents and must not run Init twice.
                let active = resolve_route(&next_route).map(|(name, _)| name);
                let mounting = mount;
                if let Some(url) = heap(|a| a.navigate.take()) {
                    next_route = url;
                } else if !mount { break; }
                mount = false;
                redirects += 1;
                let Some((module, _)) = resolve_route(&next_route) else {
                    heap(|a| a.failed = true);
                    break;
                };
                if redirects > 16 {
                    heap(|a| a.failed = true);
                    break;
                }
                heap(|a| a.route = next_route.clone());
                if !mounting && active == Some(module) { break; }
                match module {
                    __INIT__
                    _ => unreachable!(),
                }
                if heap(|a| a.failed) { break; }
            }"#
    .replace("__INIT__", &init_arms);

    Ok((support, begin, dispatch, "self.route = next_route;".to_owned()))
}

fn emit_service_adapter(
    p: &StoreProgram,
    name: &str,
    callback: &str,
    units: &HashMap<String, (usize, usize)>,
    backend: AaceDesktopBackend,
) -> Result<String, String> {
    let slot_of = |key: &str| -> Result<String, String> {
        let fk = p.name(&p.store, &format!("{name}_{key}"));
        p.field_by_key(&fk)
            .map(|f| f.slot.clone())
            .ok_or_else(|| format!("aace.store_compile/missing service slot {fk}"))
    };
    let api_fns: Vec<&StoreFunction> = p
        .functions
        .iter()
        .filter(|f| f.module == "back.api")
        .collect();
    let result_types = p
        .messages
        .get(callback)
        .ok_or_else(|| format!("aace.store_compile/unknown service callback {callback}"))?;
    if result_types.len() != 1 {
        return Err(format!(
            "aace.store_compile/unsupported completion type {result_types:?}"
        ));
    }
    let Some(res_members) = p.types.get(&result_types[0]) else {
        return Err(format!(
            "aace.store_compile/unknown completion type {}",
            result_types[0]
        ));
    };
    let member_keys: HashSet<&str> = res_members.iter().map(|(k, _)| k.as_str()).collect();
    let expected: HashSet<&str> = ["request", "ok", "status", "rows"].into_iter().collect();
    if member_keys != expected {
        return Err(format!(
            "aace.store_compile/unsupported completion type {result_types:?}"
        ));
    }
    let rows_ty = res_members
        .iter()
        .find(|(k, _)| k == "rows")
        .map(|(_, v)| v.as_str())
        .unwrap();
    let listings: Vec<&StoreFunction> = api_fns
        .iter()
        .copied()
        .filter(|f| f.params.is_empty() && f.result == rows_ty)
        .collect();
    if listings.len() != 1 {
        return Err("aace.store_compile/ambiguous or missing service listing fn".to_owned());
    }
    let listing = listings[0];

    let mut cases = Vec::new();
    for f in &api_fns {
        let mut args = Vec::with_capacity(f.params.len());
        for (k, _) in &f.params {
            args.push(format!("slot({})", slot_of(k)?));
        }
        let invoke = format_call(f, &args, units, backend);
        let body = if f.symbol == listing.symbol {
            "true".to_owned()
        } else if f.result.starts_with('?') {
            format!("{invoke} != 0")
        } else if f.result == "bool" {
            format!("host(10, {invoke}, 0, 0) == 1")
        } else {
            format!("{{ {invoke}; true }}")
        };
        cases.push(format!("\"{}\" => {body},", f.local_name));
    }

    let cb_idx = *p
        .names
        .get(&(p.entry.clone(), callback.to_owned()))
        .ok_or_else(|| format!("aace.store_compile/missing entry callback {callback}"))?;
    let completion = format_call(
        &p.functions[cb_idx],
        &["arg(completion)".to_owned()],
        units,
        backend,
    );
    let list_call = format_call(listing, &[], units, backend);

    Ok(format!(
        r#"
        if field({s_pend}) == true {{
            let request = field({s_req});
            let operation = field({s_op});
            let success = match operation.as_str().unwrap_or_default() {{
                {cases}
                _ => {{ heap(|a| a.failed = true); false }}
            }};
            let rows = {list_call};
            let rows = heap(|a| a.get(rows).cloned().unwrap_or_default());
            let completion = json!({{"request":request, "ok":true,
                "status":if success {{ 0 }} else {{ 404 }}, "rows":rows}});
            {completion};
        }}"#,
        s_pend = slot_of("pending")?,
        s_req = slot_of("request")?,
        s_op = slot_of("operation")?,
        cases = cases.join("\n"),
    ))
}

fn emit_async_reads_code(
    p: &StoreProgram,
    async_reads: &[(String, String)],
    units: &HashMap<String, (usize, usize)>,
    backend: AaceDesktopBackend,
) -> Result<String, String> {
    let mut sorted = async_reads.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    let mut resolved: Vec<(String, usize)> = Vec::new();
    for (msg_name, target) in sorted {
        if !p.messages.contains_key(&msg_name) {
            return Err(format!(
                "aace.store_compile/unknown async_read message {msg_name}"
            ));
        }
        let fn_idx = if let Some((mod_name, lname)) = target.rsplit_once('.') {
            *p.names
                .get(&(mod_name.to_owned(), lname.to_owned()))
                .ok_or_else(|| format!("aace.store_compile/unknown async_read target {target:?}"))?
        } else {
            let mut matches: Vec<usize> = p
                .functions
                .iter()
                .enumerate()
                .filter(|(_, f)| f.module == "back.api" && f.local_name == target)
                .map(|(i, _)| i)
                .collect();
            if matches.is_empty() {
                matches = p
                    .functions
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.local_name == target && !f.handler)
                    .map(|(i, _)| i)
                    .collect();
            }
            if matches.len() != 1 {
                return Err(format!(
                    "aace.store_compile/ambiguous or missing async_read target {target:?}"
                ));
            }
            matches[0]
        };
        resolved.push((msg_name, fn_idx));
    }

    let mut target_arms = Vec::new();
    for (msg_name, idx) in &resolved {
        let pat = if p.messages[msg_name].is_empty() {
            ""
        } else {
            "(..)"
        };
        target_arms.push(format!("AppMsg::{msg_name}{pat} => Some({idx}),"));
    }

    let mut arity_arms = Vec::new();
    let mut worker_arms = Vec::new();
    let mut seen = HashSet::new();
    for (_, idx) in &resolved {
        if !seen.insert(*idx) {
            continue;
        }
        let f = &p.functions[*idx];
        let n = f.params.len();
        arity_arms.push(format!("{idx} => Some({n}),"));
        let load_args: Vec<String> = (0..n).map(|j| format!("arg(args[{j}].clone())")).collect();
        worker_arms.push(format!("{idx} => {},", format_call(f, &load_args, units, backend)));
    }

    Ok(format!(
        r#"
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AsyncOutcome {{
    Committed,
    Pending,
    Noop,
    Failed,
}}

enum AsyncStep {{
    Capture {{ target_idx: i32 }},
    Suspended {{ fn_idx: i32, args: Vec<V> }},
    Complete {{ expected_idx: i32, expected_args: Vec<V>, result: V }},
    Consumed,
}}

thread_local! {{
    static ASYNC_STEP: std::cell::RefCell<Option<AsyncStep>> = const {{ std::cell::RefCell::new(None) }};
}}

struct AsyncClear;
impl Drop for AsyncClear {{
    fn drop(&mut self) {{
        ASYNC_STEP.with(|slot| slot.replace(None));
    }}
}}

fn async_read_arity(idx: i32) -> Option<usize> {{
    match idx {{
        {arity_arms}
        _ => None,
    }}
}}

fn async_extract_args(arity: usize, x: i32, y: i32, z: i32, more: [i32; 32]) -> Vec<V> {{
    let mut handles = Vec::with_capacity(arity);
    for i in 0..arity {{
        let h = match i {{
            0 => x,
            1 => y,
            2 => z,
            k => more[k - 3],
        }};
        handles.push(h);
    }}
    heap(|a| handles.into_iter().map(|h| a.get(h).cloned().unwrap_or(V::Null)).collect())
}}

fn async_intercept(idx: i32, x: i32, y: i32, z: i32, more: [i32; 32]) -> Option<i32> {{
    let arity = async_read_arity(idx)?;
    ASYNC_STEP.with(|slot| {{
        let mut guard = slot.borrow_mut();
        let state = guard.as_mut()?;
        match std::mem::replace(state, AsyncStep::Consumed) {{
            AsyncStep::Capture {{ target_idx }} if target_idx == idx => {{
                let args = async_extract_args(arity, x, y, z, more);
                *state = AsyncStep::Suspended {{ fn_idx: idx, args }};
                heap(|a| a.failed = true);
                Some(0)
            }}
            AsyncStep::Complete {{ expected_idx, expected_args, result }} if expected_idx == idx => {{
                let args = async_extract_args(arity, x, y, z, more);
                if args == expected_args {{
                    Some(arg(result))
                }} else {{
                    heap(|a| a.failed = true);
                    Some(0)
                }}
            }}
            AsyncStep::Capture {{ target_idx }} => {{
                *state = AsyncStep::Capture {{ target_idx }};
                None
            }}
            _ => {{
                heap(|a| a.failed = true);
                Some(0)
            }}
        }}
    }})
}}

fn run_async_read(fn_idx: i32, args: &[V], model: &V, db: &V) -> Option<V> {{
    heap(|a| a.load(model, db));
    let ret = match fn_idx {{
        {worker_arms}
        _ => return None,
    }};
    heap(|a| {{
        let frame = std::mem::take(a);
        if frame.failed {{ None }} else {{ frame.get(ret).cloned() }}
    }})
}}

struct AsyncJob {{
    fn_idx: i32,
    args: Vec<V>,
    model: V,
    db: V,
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AsyncTicket(u64);

struct AsyncQueue {{
    jobs: Option<std::sync::mpsc::SyncSender<AsyncJob>>,
    replies: std::sync::mpsc::Receiver<Result<V, String>>,
    accepted: u64,
    returned: u64,
}}

impl AsyncQueue {{
    fn new(capacity: u16) -> std::io::Result<Self> {{
        let cap = usize::from(capacity.max(1));
        let (jobs, incoming) = std::sync::mpsc::sync_channel::<AsyncJob>(cap);
        let (outgoing, replies) = std::sync::mpsc::sync_channel::<Result<V, String>>(cap);
        std::thread::Builder::new()
            .name("aace-async-read".into())
            .spawn(move || {{
                for job in incoming {{
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{
                        if let Ok(ms_raw) = std::env::var("AACE_ASYNC_TEST_DELAY_MS") {{
                            if let Ok(ms) = ms_raw.trim().parse::<u64>() {{
                                if ms > 0 {{
                                    std::thread::sleep(std::time::Duration::from_millis(ms));
                                }}
                            }}
                        }}
                        run_async_read(job.fn_idx, &job.args, &job.model, &job.db)
                    }}));
                    let reply = match outcome {{
                        Ok(Some(v)) => Ok(v),
                        Ok(None) => Err("aace_async_read_failed".to_owned()),
                        Err(_) => Err("aace_async_read_panicked".to_owned()),
                    }};
                    let _ = outgoing.send(reply);
                }}
            }})?;
        Ok(Self {{ jobs: Some(jobs), replies, accepted: 0, returned: 0 }})
    }}

    fn pending(&self) -> u64 {{ self.accepted - self.returned }}

    fn try_submit(&mut self, job: AsyncJob) -> Result<AsyncTicket, &'static str> {{
        let Some(jobs) = self.jobs.as_ref() else {{ return Err("closed"); }};
        if self.pending() >= 1 {{ return Err("full"); }}
        let next = self.accepted.checked_add(1).ok_or("exhausted")?;
        match jobs.try_send(job) {{
            Ok(()) => {{ self.accepted = next; Ok(AsyncTicket(next)) }}
            Err(std::sync::mpsc::TrySendError::Full(_)) => Err("full"),
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {{ self.jobs = None; Err("closed") }}
        }}
    }}

    fn try_result(&mut self) -> Option<(AsyncTicket, Result<V, String>)> {{
        if self.pending() == 0 {{ return None; }}
        let reply = match self.replies.try_recv() {{
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {{
                self.jobs = None;
                Err("aace_async_worker_disconnected".to_owned())
            }}
        }};
        self.returned += 1;
        Some((AsyncTicket(self.returned), reply))
    }}
}}

struct AsyncPending {{
    ticket: AsyncTicket,
    msg: AppMsg,
    fn_idx: i32,
    args: Vec<V>,
    revision: u64,
}}

#[derive(Default)]
struct AsyncDriver {{
    queue: Option<AsyncQueue>,
    pending: Option<AsyncPending>,
    later: std::collections::VecDeque<AppMsg>,
}}

#[derive(Clone, Default)]
pub struct AsyncReads(std::rc::Rc<std::cell::RefCell<AsyncDriver>>);

impl std::fmt::Debug for AsyncReads {{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{
        f.debug_struct("AsyncReads").field("busy", &self.busy()).finish()
    }}
}}

impl AsyncReads {{
    pub fn busy(&self) -> bool {{
        let d = self.0.borrow();
        d.pending.is_some() || !d.later.is_empty()
    }}
}}

fn async_read_target(msg: &AppMsg) -> Option<i32> {{
    match msg {{
        {target_arms}
        _ => None,
    }}
}}

impl App {{
    fn start_or_run_sync(&mut self, msg: AppMsg) -> AsyncOutcome {{
        let Some(target_idx) = async_read_target(&msg) else {{
            return if self.handle(msg) {{
                self.revision += 1;
                AsyncOutcome::Committed
            }} else {{
                AsyncOutcome::Failed
            }};
        }};
        let step_result = ASYNC_STEP.with(|slot| {{
            if slot.borrow().is_some() {{
                return Err("nested async entry");
            }}
            slot.replace(Some(AsyncStep::Capture {{ target_idx }}));
            let _clear = AsyncClear;
            let committed = self.handle(msg.clone());
            Ok((committed, slot.take()))
        }});
        match step_result {{
            Ok((true, Some(AsyncStep::Capture {{ .. }} | AsyncStep::Consumed))) => {{
                self.revision += 1;
                AsyncOutcome::Committed
            }}
            Ok((false, Some(AsyncStep::Suspended {{ fn_idx, args }}))) => {{
                let mut d = self.reads.0.borrow_mut();
                if d.queue.is_none() {{
                    let Ok(q) = AsyncQueue::new(1) else {{ return AsyncOutcome::Failed; }};
                    d.queue = Some(q);
                }}
                let job = AsyncJob {{
                    fn_idx,
                    args: args.clone(),
                    model: self.model.clone(),
                    db: self.db.clone(),
                }};
                let Ok(ticket) = d.queue.as_mut().unwrap().try_submit(job) else {{
                    return AsyncOutcome::Failed;
                }};
                d.pending = Some(AsyncPending {{
                    ticket,
                    msg,
                    fn_idx,
                    args,
                    revision: self.revision,
                }});
                AsyncOutcome::Pending
            }}
            _ => AsyncOutcome::Failed,
        }}
    }}

    fn poll_async(&mut self) -> AsyncOutcome {{
        let maybe_done = {{
            let mut d = self.reads.0.borrow_mut();
            if d.pending.is_some() {{
                match d.queue.as_mut().unwrap().try_result() {{
                    None => return AsyncOutcome::Noop,
                    Some((ticket, outcome)) => Some((d.pending.take().unwrap(), ticket, outcome)),
                }}
            }} else {{
                None
            }}
        }};
        if let Some((p, ticket, outcome)) = maybe_done {{
            if p.ticket != ticket || p.revision != self.revision {{
                return AsyncOutcome::Failed;
            }}
            let val = outcome.unwrap_or_else(|err| json!({{"ok": false, "err_code": err}}));
            let res = ASYNC_STEP.with(|slot| {{
                if slot.borrow().is_some() {{
                    return Err("nested async resume");
                }}
                slot.replace(Some(AsyncStep::Complete {{
                    expected_idx: p.fn_idx,
                    expected_args: p.args,
                    result: val,
                }}));
                let _clear = AsyncClear;
                let committed = self.handle(p.msg);
                Ok((committed, slot.take()))
            }});
            return match res {{
                Ok((true, Some(AsyncStep::Consumed))) => {{
                    self.revision += 1;
                    AsyncOutcome::Committed
                }}
                _ => AsyncOutcome::Failed,
            }};
        }}
        let next_msg = self.reads.0.borrow_mut().later.pop_front();
        if let Some(msg) = next_msg {{
            return self.start_or_run_sync(msg);
        }}
        AsyncOutcome::Noop
    }}

    fn on_async_msg(&mut self, msg: AppMsg) -> AsyncOutcome {{
        if matches!(msg, AppMsg::__AsyncPoll) {{
            return self.poll_async();
        }}
        if self.reads.busy() {{
            let mut d = self.reads.0.borrow_mut();
            if d.later.len() >= 256 {{
                return AsyncOutcome::Failed;
            }}
            d.later.push_back(msg);
            return AsyncOutcome::Pending;
        }}
        self.start_or_run_sync(msg)
    }}
}}
"#,
        arity_arms = arity_arms.join("\n"),
        worker_arms = worker_arms.join("\n"),
        target_arms = target_arms.join("\n"),
    ))
}

fn emit_validator(p: &StoreProgram, ty: &str, var: &str, mod_name: &str) -> Result<String, String> {
    if let Some(inner) = ty.strip_prefix('?') {
        return Ok(format!(
            "(({var}).is_null() || ({}))",
            emit_validator(p, inner, var, mod_name)?
        ));
    }
    if matches!(ty, "Val" | "any") {
        return Ok("true".to_owned());
    }
    if matches!(ty, "Object" | "object" | "Map" | "map") {
        return Ok(format!("({var}).is_object()"));
    }
    if matches!(ty, "List" | "list") {
        return Ok(format!("({var}).is_array()"));
    }
    let re_fixed = Regex::new(r"^\[(\d+)\](.+)$").unwrap();
    if let Some(caps) = re_fixed.captures(ty) {
        let size: usize = caps[1].parse().unwrap_or(0);
        let elem = emit_validator(p, &caps[2], "v", mod_name)?;
        return Ok(format!(
            "({var}).as_array().is_some_and(|a| a.len() == {size} && a.iter().all(|v| {elem}))"
        ));
    }
    if let Some(inner) = ty.strip_prefix("[]") {
        let elem = emit_validator(p, inner, "v", mod_name)?;
        return Ok(format!(
            "({var}).as_array().is_some_and(|a| a.iter().all(|v| {elem}))"
        ));
    }
    let types = p.types_for(mod_name);
    if let Some(members) = types.get(ty) {
        let mut parts = Vec::with_capacity(members.len());
        for (k, t) in members {
            parts.push(emit_validator(p, t, &format!("&({var})[\"{k}\"]"), mod_name)?);
        }
        return Ok(if parts.is_empty() {
            "true".to_owned()
        } else {
            parts.join(" && ")
        });
    }
    match ty {
        "str" | "Str" => Ok(format!("({var}).is_string()")),
        "int" | "i64" => Ok(format!("({var}).as_i64().is_some()")),
        "u64" => Ok(format!("({var}).as_u64().is_some()")),
        "float" => Ok(format!("({var}).is_number()")),
        "bool" => Ok(format!("({var}).is_boolean()")),
        other => Err(format!("aace.store_compile/unknown validator type {other}")),
    }
}

pub fn emit_store_bindings(
    p: &StoreProgram,
    groups: &[std::ops::Range<usize>],
    backend: AaceDesktopBackend,
    async_reads: &[(String, String)],
) -> Result<String, String> {
    let mut lines: Vec<String> = vec![TPL_STORE_HOST_RS.to_owned()];

    let has_autodown = p.views.iter().any(|(_, toks)| {
        toks.iter()
            .any(|t| matches!(t.text.as_str(), "autodown" | "autodown_editor"))
    });
    if has_autodown {
        let bridge = TPL_EDITOR_BRIDGE_RS
            .replace(
                "editor.m6_scroll_state()",
                "{ let vp = editor.viewport_state(); (vp.first_visible_line, vp.scroll_y as u64) }",
            )
            .replace(
                "if parse_json(&ce::code_editor_reveal_range(key, &request.to_string()))[\"ok\"] != true {",
                "let _pos = |off: usize| -> ce::EditorPosition {\n                let pref = &self.text[..off];\n                let ln = pref.bytes().filter(|&v| v == b'\\n').count();\n                let col = pref.rsplit('\\n').next().unwrap_or_default().len();\n                ce::EditorPosition { line: ln, byte: col }\n            };\n            let _ = request;\n            if ce::code_editor_reveal_range(key, ce::EditorRange { start: _pos(a), end: _pos(b) }, Some(self.rev), None).status != ce::RevealStatus::Applied {",
            );
        lines.push(format!(
            "#[allow(dead_code, unused_imports)]\nmod __native_editor_ops {{\npub(super) fn read_mode_copy() -> bool {{ auto_ui_runtime::ui::autodown_editor::core::read_mode_copy() }}\npub(super) fn read_mode_select_all() -> bool {{ auto_ui_runtime::ui::autodown_editor::core::read_mode_select_all() }}\n{bridge}\n{TPL_EDITOR_OUTLINE_RS}\n{TPL_EDITOR_ANCHOR_RS}\n}}"
        ));
    } else {
        lines.push(
            r#"#[allow(dead_code, unused_variables)]
mod __native_editor_ops {
    use serde_json::{json, Value};
    pub(super) fn read_mode_copy() -> bool { false }
    pub(super) fn read_mode_select_all() -> bool { false }
    pub(super) fn parse_json(raw: &str) -> Value { serde_json::from_str(raw).unwrap_or_else(|e| json!({"ok":false,"error":e.to_string()})) }
    pub(super) fn focus(_k: &str) -> bool { false }
    pub(super) fn get_selection(_k: &str) -> String { String::new() }
    pub(super) fn view_snapshot(_k: &str) -> String { String::new() }
    pub(super) fn view_restore(_k: &str, _r: &str, _g: i64) -> String { json!({"status":"stale"}).to_string() }
    pub(super) fn reveal_range(_k: &str, _a: i64, _b: i64, _f: bool) -> bool { false }
    pub(super) fn set_find_highlights(_k: &str, _r: &str, _a: i64) -> bool { false }
    pub(super) fn replace_batch(_k: &str, _r: &str) -> bool { false }
    pub(super) fn replace_range(_k: &str, _a: i64, _b: i64, _s: &str) -> bool { false }
    pub(super) fn extract_outline(_s: &str, _f: &str, _r: i64) -> String { json!({"ok":false}).to_string() }
    pub(super) fn resolve_anchor(_s: &str, _f: &str, _r: i64, _q: &str) -> String { json!({"status":"missing"}).to_string() }
    pub(super) fn schedule_anchor_reveal(_s: i64, _k: &str, _m: &str, _l: i64, _a: &str, _i: &str, _us: i64, _ue: i64, _u: i64, _g: i64, _lb: &str) -> bool { false }
    pub(super) fn cancel_anchor_reveal() -> bool { false }
}"#
            .to_owned(),
        );
    }

    let lit_json = serde_json::to_string(&p.constants).unwrap_or_else(|_| "[]".to_owned());
    lines.push(format!("const LITERALS: &[&str] = &{lit_json};"));
    let track = if backend == AaceDesktopBackend::Aav {
        "vm"
    } else {
        "desktop"
    };
    lines.push(format!("const TRACK: &str = {};", rust_quote(track)));
    let media_root_expr = match p.package.get("media_root").and_then(|v| v.as_str()) {
        Some(mr) => format!("Some({})", rust_quote(mr)),
        None => "None".to_owned(),
    };
    lines.push(format!("const MEDIA_ROOT: Option<&str> = {media_root_expr};"));

    let mut fields_arr = Vec::with_capacity(p.fields.len());
    let mut validators = Vec::with_capacity(p.fields.len());
    for f in &p.fields {
        let db = f.default_module.starts_with("back.");
        fields_arr.push(format!("(\"{}\",{})", f.key, db));
        let root_var = if db { "db" } else { "model" };
        validators.push(emit_validator(
            p,
            &f.ty,
            &format!("&{root_var}[\"{}\"]", f.key),
            &f.default_module,
        )?);
    }
    lines.push(format!(
        "const FIELDS: &[(&str,bool)] = &[{}];",
        fields_arr.join(",")
    ));
    let valid_expr = if validators.is_empty() {
        "true".to_owned()
    } else {
        validators.join(" &&\n")
    };
    lines.push(format!(
        "fn valid_fields(model: &V, db: &V) -> bool {{\n{valid_expr}\n}}"
    ));

    let mut units: HashMap<String, (usize, usize)> = HashMap::new();
    for (unit, grp) in groups.iter().enumerate() {
        for (local, i) in grp.clone().enumerate() {
            units.insert(p.functions[i].symbol.clone(), (unit, local + 2));
        }
    }

    // Runtime local GET /api/... dispatcher
    let mut local_get_arms = Vec::new();
    let mut seen_get_paths = HashSet::new();
    if let Some(eps) = p.package.get("endpoints").and_then(|v| v.as_array()) {
        for ep in eps {
            let method = ep["method"].as_str().unwrap_or("");
            let epath = ep["path"].as_str().unwrap_or("");
            if method != "GET" || epath.contains(':') {
                continue;
            }
            let fn_name = ep["function"].as_str().unwrap_or("");
            let Some(&fi) = p.names.get(&("back.api".to_owned(), fn_name.to_owned())) else {
                continue;
            };
            let efn = &p.functions[fi];
            if !efn.params.is_empty() || !units.contains_key(&efn.symbol) {
                continue;
            }
            if !seen_get_paths.insert(epath.to_owned()) {
                continue;
            }
            let invoke = format_call(efn, &[], &units, backend);
            local_get_arms.push(format!(
                "{} => {{ let h = {invoke}; let body = heap(|a| {{ let v = a.get(h).cloned().unwrap_or(V::Null); if let V::String(s) = v {{ s }} else {{ v.to_string() }} }}); return arg(json!({{\"status\": 200, \"body\": body}})); }}",
                rust_quote(epath)
            ));
        }
    }
    let local_get_block = if local_get_arms.is_empty() {
        String::new()
    } else {
        format!(
            "\n        if op == 99 && x == 0 && !heap(|a| a.failed) {{\n            if let Some(u) = heap(|a| a.get(y).and_then(|v| v.as_str()).map(|s| s.to_owned())) {{\n                if u.starts_with('/') {{\n                    let path = u.split('?').next().unwrap_or(&u);\n                    match path {{\n                        {}\n                        _ => {{}}\n                    }}\n                }}\n            }}\n        }}",
            local_get_arms.join("\n                        ")
        )
    };

    let async_hook = if !async_reads.is_empty() {
        "\n        if let Some(res) = async_intercept(op - 1000, x, y, z, more) { return res; }"
    } else {
        ""
    };
    lines.push(format!(
        "fn host(op:i32,x:i32,y:i32,z:i32) -> i32 {{{local_get_block}\n        if op < 1000 {{ return heap(|a| a.checked(op, x,y,z)); }}\n        let more = heap(|a| a.more);{async_hook}\n        match op - 1000 {{"
    ));

    let mut all_arg_names: Vec<String> = vec!["x".to_owned(), "y".to_owned(), "z".to_owned()];
    for j in 0..32 {
        all_arg_names.push(format!("more[{j}]"));
    }

    let mut routes_arms = Vec::new();
    for (i, f) in p.functions.iter().enumerate() {
        let n = f.params.len();
        if n > all_arg_names.len() {
            return Err(format!("aace.store_compile/too many parameters {}", f.name));
        }
        if let Some(ext) = p.extern_fns.get(&f.symbol) {
            let mut sc_types: Vec<String> = Vec::new();
            if let Some(sc_path) = p
                .package
                .get("rust_sidecars")
                .and_then(|m| m.get(&ext.sidecar))
                .and_then(|v| v.get("path"))
                .and_then(|v| v.as_str())
            {
                if let Ok(text) = std::fs::read_to_string(sc_path) {
                    let pat = format!(
                        r"pub\s+fn\s+{}\s*\(([^)]*)\)",
                        regex::escape(&ext.local_name)
                    );
                    if let Ok(re_sig) = Regex::new(&pat) {
                        if let Some(caps) = re_sig.captures(&text) {
                            for part in caps[1].split(',') {
                                if let Some((_, ty_part)) = part.split_once(':') {
                                    sc_types.push(ty_part.trim().to_owned());
                                }
                            }
                        }
                    }
                }
            }
            let mut conv = Vec::new();
            let mut call_arg_list = Vec::new();
            for (j, (_, pty)) in ext.params.iter().enumerate() {
                let av = &all_arg_names[j];
                match pty.as_str() {
                    "str" | "Str" => {
                        conv.push(format!(
                            "let _a{j} = heap(|a| text(a.get({av}).unwrap_or(&V::Null)));"
                        ));
                        let rs_ty = sc_types.get(j).map(|s| s.as_str()).unwrap_or("");
                        if rs_ty == "String" {
                            call_arg_list.push(format!("_a{j}"));
                        } else {
                            call_arg_list.push(format!("_a{j}.as_str()"));
                        }
                    }
                    "int" | "i64" | "u64" => {
                        conv.push(format!(
                            "let _a{j} = heap(|a| integer(a.get({av}).unwrap_or(&V::Null)).unwrap_or(0));"
                        ));
                        call_arg_list.push(format!("_a{j}"));
                    }
                    "bool" => {
                        conv.push(format!(
                            "let _a{j} = heap(|a| truthy(a.get({av}).unwrap_or(&V::Null)));"
                        ));
                        call_arg_list.push(format!("_a{j}"));
                    }
                    _ => {
                        conv.push(format!(
                            "let _a{j} = heap(|a| a.get({av}).cloned().unwrap_or(V::Null));"
                        ));
                        call_arg_list.push(format!("_a{j}"));
                    }
                }
            }
            lines.push(format!(
                "{i} => {{ {} arg(V::from(crate::{}::{}({}))) }},",
                conv.join(" "),
                ext.sidecar,
                ext.local_name,
                call_arg_list.join(", ")
            ));
        } else {
            let invoke = format_call(f, &all_arg_names[..n], &units, backend);
            lines.push(format!("{i} => {invoke},"));
        }

        if p.messages.contains_key(&f.name) {
            let vars: Vec<String> = (0..n).map(|j| format!("x{j}")).collect();
            let pattern = if vars.is_empty() {
                String::new()
            } else {
                format!("({})", vars.join(","))
            };
            let call_args: Vec<String> = vars
                .iter()
                .map(|k| format!("arg(resolve_ce_msg(json!({k})))"))
                .collect();
            let invoke = format_call(f, &call_args, &units, backend);
            routes_arms.push(format!("AppMsg::{}{pattern} => {invoke},", f.name));
        }
    }
    lines.push("_ => unreachable!(),\n}\n}".to_owned());

    let (support, mut begin, navigate, mut commit) = emit_route_code(p, &units, backend)?;
    lines.push(support);
    if !p.routes.is_empty() {
        routes_arms
            .push("AppMsg::__Navigate(url) => { heap(|a| a.navigate = Some(url)); 0 },".to_owned());
    }
    if let Some(tick_idx) = p.initial_tick {
        let invoke = format_call(&p.functions[tick_idx], &[], &units, backend);
        routes_arms.push(format!("AppMsg::__TickAll => {invoke},"));
    }
    routes_arms.push("#[allow(unreachable_patterns)] _ => 0,".to_owned());

    let has_focus = p.functions.iter().any(|f| {
        let joined: String = f.tokens.iter().map(|t| t.text.as_str()).collect();
        joined.contains("ui.focus(")
    });
    let mut end = String::new();
    if has_focus {
        begin.push_str("\nlet mut next_focus = None;");
        end = "next_focus = heap(|a| a.focus.take());".to_owned();
        commit.push_str("\nif next_focus.is_some() { self.focus = next_focus; }");
    }

    let mut complete_parts = Vec::new();
    for (sname, cb) in &p.services {
        complete_parts.push(emit_service_adapter(p, sname, cb, &units, backend)?);
    }
    let mut complete = complete_parts.join("\n");

    if !p.storage_bindings.is_empty() {
        let mut restore_lines = Vec::new();
        for (sidx, (skey, sfld, smod, shandler)) in p.storage_bindings.iter().enumerate() {
            let fk = p.name(smod, sfld);
            let sslot = p
                .field_by_key(&fk)
                .ok_or_else(|| format!("aace.store_compile/missing storage field {fk}"))?
                .slot
                .clone();
            begin.push_str(&format!("\nlet _sprev_{sidx} = field({sslot});"));
            let hfn = &p.functions[p.names[&(smod.clone(), shandler.clone())]];
            let invoke = format_call(hfn, &[format!("arg(V::String(_sv_{sidx}))")], &units, backend);
            restore_lines.push(format!(
                "let _sv_{sidx} = storage_get({}); if !_sv_{sidx}.is_empty() {{ {invoke}; }}",
                rust_quote(skey)
            ));
            complete.push_str(&format!(
                "\nlet _snow_{sidx} = field({sslot}); if !_initial && _snow_{sidx} != _sprev_{sidx} {{ heap(|a| a.writes.push(({}.to_owned(), text(&_snow_{sidx})))); }}",
                rust_quote(skey)
            ));
        }
        complete = format!("if _initial {{ {} }}\n{complete}", restore_lines.join(" "));
    }

    if !p.file_bindings.is_empty() {
        let mut drain = Vec::new();
        if let Some((fmod, fhandler)) = p.file_bindings.get("file:mutate") {
            let s_pend = &p.field_by_key(&p.name(fmod, "file_mutation_pending")).unwrap().slot;
            let s_op = &p.field_by_key(&p.name(fmod, "file_mutation_operation")).unwrap().slot;
            let s_path = &p.field_by_key(&p.name(fmod, "file_mutation_path")).unwrap().slot;
            let s_tgt = &p.field_by_key(&p.name(fmod, "file_mutation_target")).unwrap().slot;
            let hfn = &p.functions[p.names[&(fmod.clone(), fhandler.clone())]];
            let invoke = format_call(hfn, &["arg(V::Bool(_ok))".to_owned()], &units, backend);
            drain.push(format!(
                r#"
            if field({s_pend}) == true {{
                let _op = text(&field({s_op}));
                let _path = text(&field({s_path}));
                let _tgt = text(&field({s_tgt}));
                let _ok = auto_host_runtime::file_session::FileMutation::from_request(&_op, &_path, &_tgt)
                    .is_some_and(|m| file_session().mutate(m).is_ok());
                {invoke};
                _progressed = true;
            }}"#
            ));
        }
        if let Some((fmod, fhandler)) = p.file_bindings.get("file:list") {
            let s_pend = &p.field_by_key(&p.name(fmod, "file_request_pending")).unwrap().slot;
            let s_path = &p.field_by_key(&p.name(fmod, "file_request_path")).unwrap().slot;
            let hfn = &p.functions[p.names[&(fmod.clone(), fhandler.clone())]];
            let invoke = format_call(hfn, &["arg(_listing)".to_owned()], &units, backend);
            drain.push(format!(
                r#"
            if field({s_pend}) == true {{
                let _path = text(&field({s_path}));
                let _res = if _path.is_empty() {{
                    file_session().list_root()
                }} else {{
                    file_session().list(std::path::Path::new(&_path))
                }};
                let _listing = match _res {{
                    Ok(l) => json!({{"ok": true, "path": l.path, "entries": l.entries}}),
                    Err(_) => json!({{"ok": false, "path": "", "entries": []}}),
                }};
                {invoke};
                _progressed = true;
            }}"#
            ));
        }
        if let Some((fmod, fhandler)) = p.file_bindings.get("file:open") {
            let s_pend = &p.field_by_key(&p.name(fmod, "file_open_pending")).unwrap().slot;
            let hfn = &p.functions[p.names[&(fmod.clone(), fhandler.clone())]];
            let invoke = format_call(hfn, &["arg(V::from(0))".to_owned()], &units, backend);
            drain.push(format!(
                r#"
            if field({s_pend}) == true {{
                {invoke};
                _progressed = true;
            }}"#
            ));
        }
        if !drain.is_empty() {
            complete.push_str(&format!(
                "\nfor _ in 0..4 {{ let mut _progressed = false;{}\nif !_progressed {{ break; }} }}",
                drain.join("\n")
            ));
        }
    }

    if let Some(inputs_idx) = p.initial_inputs {
        let init_mods: Vec<String> = p
            .props_order
            .iter()
            .filter(|m| p.names.contains_key(&((*m).clone(), "Init".to_owned())))
            .cloned()
            .collect();
        let mut watch_mods: Vec<(String, usize, Vec<String>, usize)> = Vec::new();
        for wm in &p.watches_order {
            if let Some(entries) = p.watches.get(wm) {
                for (idx, (watched, fi)) in entries.iter().enumerate() {
                    watch_mods.push((wm.clone(), idx, watched.clone(), *fi));
                }
            }
        }
        for (idx, m) in init_mods.iter().enumerate() {
            let mod_slots: Vec<String> = p.props[m]
                .iter()
                .map(|(k, _)| format!("field({})", p.field_by_key(&p.name(m, k)).unwrap().slot))
                .collect();
            begin.push_str(&format!(
                "\nlet _prev_{idx}: Vec<V> = vec![{}];",
                mod_slots.join(", ")
            ));
        }
        for (widx, (m, _, watched, _)) in watch_mods.iter().enumerate() {
            let w_slots: Vec<String> = watched
                .iter()
                .map(|k| format!("field({})", p.field_by_key(&p.name(m, k)).unwrap().slot))
                .collect();
            begin.push_str(&format!(
                "\nlet _wprev_{widx}: Vec<V> = vec![{}];",
                w_slots.join(", ")
            ));
        }
        complete.push_str(&format!(
            "\n{};",
            format_call(&p.functions[inputs_idx], &[], &units, backend)
        ));
        for (idx, m) in init_mods.iter().enumerate() {
            let mod_slots: Vec<String> = p.props[m]
                .iter()
                .map(|(k, _)| format!("field({})", p.field_by_key(&p.name(m, k)).unwrap().slot))
                .collect();
            let now = format!("vec![{}]", mod_slots.join(", "));
            let init_fn = &p.functions[p.names[&(m.clone(), "Init".to_owned())]];
            complete.push_str(&format!(
                "\nif _initial || _prev_{idx} != {now} {{ {}; }}",
                format_call(init_fn, &[], &units, backend)
            ));
        }
        for (widx, (m, _, watched, fi)) in watch_mods.iter().enumerate() {
            let w_slots: Vec<String> = watched
                .iter()
                .map(|k| format!("field({})", p.field_by_key(&p.name(m, k)).unwrap().slot))
                .collect();
            let now = format!("vec![{}]", w_slots.join(", "));
            let wfn = &p.functions[*fi];
            complete.push_str(&format!(
                "\nif _initial || _wprev_{widx} != {now} {{ {}; }}",
                format_call(wfn, &[], &units, backend)
            ));
        }
        for m in &p.props_order {
            if let Some(&ti) = p.names.get(&(m.clone(), "Tick".to_owned())) {
                complete.push_str(&format!(
                    "\nif _initial {{ {}; }}",
                    format_call(&p.functions[ti], &[], &units, backend)
                ));
            }
        }
    }

    if !p.widget_context_bindings.is_empty() {
        let mut ctx_calls = Vec::new();
        for (cidx, (cmod, chandler)) in p.widget_context_bindings.iter().enumerate() {
            let cfn = &p.functions[p.names[&(cmod.clone(), chandler.clone())]];
            let all = [
                format!("arg(V::String(format!(\"ctx-{cmod}-{cidx}\")))"),
                "arg(V::from(1200))".to_owned(),
            ];
            let n = cfn.params.len().min(all.len());
            ctx_calls.push(format!("{};", format_call(cfn, &all[..n], &units, backend)));
        }
        complete.push_str(&format!("\nif _initial {{ {} }}", ctx_calls.join(" ")));
    }

    lines.push(
        r#"fn resolve_ce_msg(v: V) -> V {
    if let V::String(ref s) = v {
        if let Some(key) = s.strip_prefix("__aace_ce_key__:") {
            return V::String(auto_ui_runtime::ui::code_editor::code_editor_text(key).unwrap_or_default());
        }
    }
    v
}
"#
        .to_owned(),
    );

    if !async_reads.is_empty() {
        lines.push(emit_async_reads_code(p, async_reads, &units, backend)?);
    }

    let pkg_name = p.package["name"].as_str().unwrap_or("app");
    let init_model_call = format_call(
        &p.functions[p.initial_model.unwrap()],
        &[],
        &units,
        backend,
    );
    let init_db_call = format_call(
        &p.functions[p.initial_database.unwrap()],
        &[],
        &units,
        backend,
    );
    let init_check = if p.messages.contains_key("Init") {
        "matches!(msg, AppMsg::Init)"
    } else {
        "false"
    };
    let queries = emit_query_methods(p, &units, backend);

    lines.push(format!(
        r#"
const DATABASE_KEY: &str = concat!("aace.store.v1.", {pkg_name_q});
impl App {{
    {queries}
    fn initialize(&mut self) -> bool {{
        let saved = storage_get(DATABASE_KEY);
        heap(|a| a.load(&self.model, &self.db));
        let Some((model, mut db)) = enter(|| {{
            {init_model_call};
            {init_db_call};
        }}) else {{ return false; }};
        if !saved.is_empty() {{
            if let Some(previous) = serde_json::from_str::<V>(&saved).ok()
                .filter(|v| valid_fields(&model, v)) {{
                db = previous;
            }} else {{
                // Keep a corrupt or newer snapshot intact. The default data
                // remains usable for this session, without replacing the file.
                eprintln!("Store snapshot is invalid, using temporary data");
                self.temporary = true;
            }}
        }}
        self.model = model;
        self.db = db;
        self.query_cache.borrow_mut().clear();
        true
    }}

    fn handle(&mut self, msg: AppMsg) -> bool {{
        heap(|a| a.load(&self.model, &self.db));
        {begin}
        let _initial = {init_check};
        let Some((model, db)) = enter(|| {{
            match msg {{
                {routes_body}
            }};
            {navigate}
            {complete}
            {end}
        }}) else {{ return false; }};
        {commit}
        if !self.temporary && self.db != db {{ storage_set(DATABASE_KEY, &db.to_string()); }}
        self.model = model;
        self.db = db;
        self.query_cache.borrow_mut().clear();
        true
    }}
}}"#,
        pkg_name_q = rust_quote(pkg_name),
        routes_body = routes_arms.join("\n"),
    ));

    Ok(lines.join("\n"))
}

/// Compile a Store package end-to-end in pure Rust (parallel AST parse, IR lowering,
/// partitioning, SDK compile, bindings generation, archive + `units.json`).
pub fn compile_store_app(
    package: &Value,
    frontend: &Path,
    out_dir: &Path,
    backend: AaceDesktopBackend,
    sdk: &ValidatedAaceSdk,
    vm_src: Option<&Path>,
    jobs: usize,
    namespace: &str,
    emit_trap: bool,
    async_reads: &[(String, String)],
) -> Result<(StoreProgram, String, Option<PathBuf>), String> {
    let ast_dir = out_dir.join("ast");
    let _ = parse_store_modules_parallel(package, frontend, &ast_dir, jobs)?;

    let program = StoreProgram::build(package.clone())?;
    let arities: Vec<usize> = program.functions.iter().map(|f| f.params.len()).collect();
    let handlers: Vec<bool> = program.functions.iter().map(|f| f.handler).collect();
    let partitioned = partition_units(&program.units, &arities, &handlers, 16_500);
    let groups: Vec<std::ops::Range<usize>> = partitioned.iter().map(|(g, _)| g.clone()).collect();
    let p_units: Vec<PartitionUnit> = partitioned.into_iter().map(|(_, u)| u).collect();

    let code_dir = out_dir.join("code");
    let compiled = compile_units_parallel(&p_units, backend, sdk, &code_dir, jobs, namespace)?;
    let mut body = emit_store_bindings(&program, &groups, backend, async_reads)?;
    if backend == AaceDesktopBackend::Aac && !cfg!(windows) && emit_trap {
        body.push_str(LINUX_AAC_TRAP_RS);
    }

    let objects: Vec<PathBuf> = compiled
        .iter()
        .filter_map(|c| c.object.clone())
        .collect();
    if backend == AaceDesktopBackend::Aav {
        let vm_dir = vm_src.ok_or_else(|| "aace.store_compile/missing-vm-src".to_owned())?;
        body.push_str(&emit_vm_module(vm_dir, &objects)?);
    } else {
        for c in &compiled {
            body.push_str(&c.rust_mod);
        }
    }

    let library = if backend == AaceDesktopBackend::Aac {
        Some(archive_libs(&code_dir, &objects)?)
    } else {
        None
    };

    let rt_path = code_dir.join("runtime.rs");
    std::fs::write(&rt_path, body.as_bytes())
        .map_err(|e| format!("aace.store_compile/write-runtime: {e}"))?;

    let unit_records: Vec<_> = compiled.iter().map(|c| &c.record).collect();
    let fields_map: BTreeMap<&str, (&str, &str)> = program
        .fields
        .iter()
        .map(|f| (f.key.as_str(), (f.ty.as_str(), f.slot.as_str())))
        .collect();
    let fns_meta: Vec<Value> = program
        .functions
        .iter()
        .map(|f| {
            json!({
                "name": f.name,
                "module": f.module,
                "symbol": f.symbol,
                "params": f.params,
                "result": f.result,
                "handler": f.handler,
                "span": [f.start, f.end],
            })
        })
        .collect();
    write_json_pretty(
        &code_dir.join("units.json"),
        &json!({
            "backend": backend.as_str(),
            "units": unit_records,
            "sdk": sha256_file_hex(&sdk.sdk_root.join("sdk-manifest.json"))?,
            "rust": sha256_bytes_hex(body.as_bytes()),
            "fields": fields_map,
            "functions": fns_meta,
        }),
    )?;

    Ok((program, body, library))
}
