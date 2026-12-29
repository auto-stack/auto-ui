//! Host operations that predate the checked package standard library. The
//! request channel is private to the AV worker and has no network transport.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::OnceLock;
use tokio::runtime::{Builder, Runtime};

use ace_av_core::http_client::{HttpFailure, HttpProvider};
use ace_core::source::cst::packages_age_grammar;
use ace_syntax_runtime::{
    lexer::lex_all,
    snapshot::{PageStore, Snapshot},
};
use auto_host_runtime::native_std::{fs, re};
use auto_native_std::{http, sys};
use serde_json::{json, Value};

use super::{ProxyReply, ProxyRequest};

mod files;
pub(super) use files::serve_file;
mod terminal;
mod uploads;

static SERVICE_RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();

fn service_runtime() -> Result<&'static Runtime, String> {
    SERVICE_RUNTIME
        .get_or_init(|| {
            // Terminal cleanup scheduled by the executor must run even when
            // this worker is idle and there are no more incoming requests.
            let runtime = Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?;
            auto_web::http_upload_service::install_upload_executor_service();
            Ok(runtime)
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub(super) const FILE_RESPONSE: &str = "__DesktopAvFileResponse";

pub(super) const UPLOAD_REQUEST: &str = "__DesktopAvUploadRequest";
const UPLOAD_SESSION: &str = "__DesktopAvUploadSession";
const UPLOAD_RECEIPT: &str = "__DesktopAvUploadReceipt";

type Operation = (&'static str, &'static str, &'static str, &'static str);
const OPERATIONS: &[Operation] = &[
    ("json.keys", "json_keys", "object str", "List<Str>"),
    ("Env.local_data_dir", "local_data_dir", "", "str"),
    (
        "http.post_json",
        "http_post_json",
        "url str, body str",
        "str",
    ),
    (
        "Term.engine_spawn",
        "term_engine_spawn",
        "cols int, rows int",
        "int",
    ),
    ("Term.engine_free", "term_engine_free", "handle int", "bool"),
    (
        "Term.engine_write_line",
        "term_engine_write_line",
        "handle int, line str",
        "bool",
    ),
    (
        "Term.engine_interrupt",
        "term_engine_interrupt",
        "handle int",
        "int",
    ),
    (
        "Term.engine_resize",
        "term_engine_resize",
        "handle int, cols int, rows int",
        "bool",
    ),
    ("Term.engine_rows", "term_engine_rows", "handle int", "List<Str>"),
    (
        "Term.engine_is_exited",
        "term_engine_is_exited",
        "handle int",
        "bool",
    ),
    (
        "http.file_response",
        "file_response",
        "root str, relative_path str, options str",
        FILE_RESPONSE,
    ),
    (
        "http.upload_receive",
        "upload_receive",
        "req __DesktopAvUploadRequest, root str, staging str, options str",
        UPLOAD_SESSION,
    ),
    ("http.upload_metadata", "upload_metadata", "session __DesktopAvUploadSession", "str"),
    (
        "http.upload_commit",
        "upload_commit",
        "session __DesktopAvUploadSession, target str",
        UPLOAD_RECEIPT,
    ),
    (
        "http.upload_reject",
        "upload_reject",
        "session __DesktopAvUploadSession, status int, message str",
        UPLOAD_RECEIPT,
    ),
    ("http.upload_error", "upload_error", "status int, message str", UPLOAD_RECEIPT),
    (
        "File.read_text_range",
        "read_range",
        "path str, offset int, limit int",
        "str",
    ),
    ("File.read_bytes", "read_bytes", "path str", "List"),
    (
        "File.write_bytes",
        "write_bytes",
        "path str, bytes List",
        "int",
    ),
    ("fs.read_text", "fs_read_text", "path str", "str"),
    ("fs.write", "fs_write_text", "path str, content str", "bool"),
    ("http.get", "http_get", "url str", "__DesktopAvHttpReply"),
    ("http.delete", "http_delete", "url str", "__DesktopAvHttpReply"),
    (
        "http.post",
        "http_post",
        "url str, body str",
        "__DesktopAvHttpReply",
    ),
    (
        "http.post_json_reply",
        "http_post_json_reply",
        "url str, body str",
        "__DesktopAvHttpReply",
    ),
    (
        "http.put",
        "http_put",
        "url str, body str",
        "__DesktopAvHttpReply",
    ),
    (
        "http.put_json",
        "http_put_json",
        "url str, body str",
        "__DesktopAvHttpReply",
    ),
    ("fs.session_root", "fs_session_root", "", "str"),
    ("fs.session_list", "fs_session_list", "path str", "str"),
    (
        "fs.session_mutate",
        "fs_session_mutate",
        "operation str, path str, target str",
        "bool",
    ),
    ("fs.metadata", "file_size", "path str", "int"),
    ("Hash.file_sha256", "file_sha256", "path str", "str"),
    ("time.local_timestamp", "local_timestamp", "", "str"),
    ("fs.list_dir", "walk", "path str", "str"),
    ("fs.dir_names", "dir_names", "path str", "List<str>"),
    ("fs.read_dir", "read_dir", "path str", "str"),
    ("fs.canonical", "canonical", "path str", "str"),
    ("fs.join", "file_join", "path str, child str", "str"),
    ("fs.parent", "file_parent", "path str", "str"),
    ("fs.ext", "file_ext", "path str", "str"),
    ("fs.mtime", "mtime", "path str", "int"),
    ("fs.is_dir", "is_dir", "path str", "bool"),
    ("fs.create_dir", "create_dir", "path str", "int"),
    ("fs.copy_recursive", "copy_tree", "src str, dst str", "bool"),
    ("fs.rename", "rename", "src str, dst str", "bool"),
    ("fs.remove_dir", "remove_dir", "path str", "bool"),
    ("fs.remove_dir_all", "remove_dir_all", "path str", "bool"),
    ("fs.delete", "delete", "path str", "int"),
    ("fs.open_default", "fs_open_default", "path str", "int"),
    ("sys.cpu_usage", "sys_cpu_usage", "", "float"),
    ("sys.cpu_count", "sys_cpu_count", "", "int"),
    ("sys.cpu_brand", "sys_cpu_brand", "", "str"),
    ("sys.mem_used_mb", "sys_mem_used_mb", "", "int"),
    ("sys.mem_total_mb", "sys_mem_total_mb", "", "int"),
    ("sys.net_sent_kbs", "sys_net_sent_kbs", "", "float"),
    ("sys.net_recv_kbs", "sys_net_recv_kbs", "", "float"),
    ("sys.os_name", "sys_os_name", "", "str"),
    ("sys.os_version", "sys_os_version", "", "str"),
    ("sys.kernel_version", "sys_kernel_version", "", "str"),
    ("sys.hostname", "sys_hostname", "", "str"),
    ("sys.uptime_s", "sys_uptime_s", "", "int"),
    (
        "sys.cpu_core_usage",
        "sys_cpu_core_usage",
        "index int",
        "float",
    ),
    (
        "sys.processes",
        "sys_processes",
        "",
        "List<__DesktopAvProc>",
    ),
    ("sys.disks", "sys_disks", "", "List<__DesktopAvDisk>"),
    ("sys.users", "sys_users", "", "List<__DesktopAvUser>"),
    ("sys.kill", "sys_kill", "pid int", "bool"),
    ("image.open_session", "image_open_session", "path str", "str"),
    ("image.snapshot", "image_snapshot", "session str", "str"),
    ("image.current_uri", "image_current_uri", "session str", "str"),
    ("image.names", "image_names", "session str", "List<Str>"),
    (
        "image.navigate",
        "image_navigate",
        "session str, delta int",
        "str",
    ),
    (
        "image.request_view",
        "image_request_view",
        "session str, index int, viewport_width int, viewport_height int, quality int",
        "str",
    ),
    (
        "image.close_session",
        "image_close_session",
        "session str",
        "bool",
    ),
    (
        "image.session_stats",
        "image_session_stats",
        "session str",
        "str",
    ),
    ("Regex.test", "regex_test", "text str, pattern str", "bool"),
    (
        "Regex.replace",
        "regex_replace",
        "text str, pattern str, replacement str, flags str",
        "str",
    ),
    ("diff_files", "diff_files", "a str, b str, ctx int", "str"),
    (
        "diff_files_window",
        "diff_files_window",
        "a str, b str, ctx int, offset int, limit int",
        "str",
    ),
    ("diff_dirs", "diff_dirs", "a str, b str", "str"),
];

pub(super) const MODULE: &str = "__desktop_av_host";
const PREFIX: &str = "auto:backend-host:";

fn hoist_top_level_uses(source: &str) -> String {
    let mut uses = Vec::new();
    let mut rest = Vec::new();
    let mut depth: i32 = 0;
    let mut in_str = false;
    let mut escaped = false;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim();
        let is_top_use = !in_str
            && depth == 0
            && trimmed.starts_with("use ")
            && !trimmed.starts_with("use {")
            && !trimmed.contains('{');
        if is_top_use {
            if trimmed == "use auto.image" {
                continue;
            }
            uses.push(line.to_string());
            continue;
        }
        for ch in line.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            match ch {
                '\\' if in_str => escaped = true,
                '"' => in_str = !in_str,
                '{' if !in_str => depth += 1,
                '}' if !in_str => depth = depth.saturating_sub(1),
                '/' if !in_str && trimmed.starts_with("//") => break,
                _ => {}
            }
        }
        rest.push(line.to_string());
    }
    if let Some(last) = uses.last_mut() {
        if !rest.is_empty() && !last.ends_with('\n') {
            last.push('\n');
        }
    }
    uses.into_iter().chain(rest).collect()
}

pub(super) fn adapt(
    source: &str,
    used: &mut BTreeSet<&'static str>,
    has_upload: bool,
    has_file: bool,
) -> Result<String, String> {
    let hoisted = hoist_top_level_uses(source);
    let source = hoisted.as_str();
    let grammar = packages_age_grammar()?;
    let pages = std::rc::Rc::new(PageStore::new());
    let snapshot = Snapshot::from_text(&pages, source);
    let scanned = lex_all(grammar.program(), grammar.scanner(), &snapshot)
        .map_err(|error| format!("{error:?}"))?;
    let tokens = scanned
        .tokens
        .into_iter()
        .filter_map(|token| {
            let start = token.start as usize;
            let end = token.end as usize;
            let text = source.get(start..end)?;
            (!text.trim().is_empty() && !text.starts_with("//") && !text.starts_with("/*"))
                .then_some((start, end, text))
        })
        .collect::<Vec<_>>();
    let mut edits = Vec::new();
    let mut imports = BTreeSet::new();
    for (index, _) in tokens.iter().enumerate() {
        let Some(&[(_, _, "use"), (start, _, "auto"), (_, _, "."), (_, end, "term"), (_, _, ":")]) =
            tokens.get(index..index + 5)
        else {
            continue;
        };
        edits.push((start..end, MODULE.to_string()));
        let mut members = index + 5;
        while let Some(&(_, _, symbol)) = tokens.get(members) {
            if let Some(&(_, operation, _, _)) =
                terminal::OPERATIONS.iter().find(|entry| entry.0 == symbol)
            {
                used.insert(operation);
            }
            members += if tokens.get(members + 1).is_some_and(|token| token.2 == "as") {
                3
            } else {
                1
            };
            if !tokens.get(members).is_some_and(|token| token.2 == ",") {
                break;
            }
            members += 1;
        }
    }
    let mut i = 0;
    while i < tokens.len() {
        let (start, _, token) = tokens[i];
        // Rewrite `List<T>.new([ ... ])` -> `[ ... ]` for ACE package mode.
        if token == "List"
            && tokens.get(i + 1).is_some_and(|t| t.2 == "<")
            && tokens.get(i + 3).is_some_and(|t| t.2 == ">")
            && tokens.get(i + 4).is_some_and(|t| t.2 == ".")
            && tokens.get(i + 5).is_some_and(|t| t.2 == "new")
            && tokens.get(i + 6).is_some_and(|t| t.2 == "(")
            && tokens.get(i + 7).is_some_and(|t| t.2 == "[")
        {
            let mut paren_depth = 0i32;
            let mut close_paren = None;
            for (k, &(_, _, tok)) in tokens[i + 6..].iter().enumerate() {
                match tok {
                    "(" => paren_depth += 1,
                    ")" => {
                        paren_depth -= 1;
                        if paren_depth == 0 {
                            close_paren = Some(i + 6 + k);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(cp) = close_paren {
                let open_bracket_start = tokens[i + 7].0;
                let (cp_start, cp_end, _) = tokens[cp];
                edits.push((start..open_bracket_start, String::new()));
                edits.push((cp_start..cp_end, String::new()));
                i += 7;
                continue;
            }
        }
        // Rewrite void functions `fn foo(...) { ... }` (no return type) -> `fn foo(...) int { ... return 0 }`
        if token == "fn" {
            if let Some(open_rel) = tokens[i + 1..].iter().position(|t| t.2 == "(") {
                let open_idx = i + 1 + open_rel;
                let mut pdepth = 0i32;
                let mut close_idx = None;
                for (k, &(_, _, tok)) in tokens[open_idx..].iter().enumerate() {
                    match tok {
                        "(" => pdepth += 1,
                        ")" => {
                            pdepth -= 1;
                            if pdepth == 0 {
                                close_idx = Some(open_idx + k);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(ci) = close_idx {
                    if let Some(&(lb_start, lb_end, "{")) = tokens.get(ci + 1) {
                        edits.push((lb_start..lb_end, "int {".to_string()));
                        let mut bdepth = 0i32;
                        let mut rb_idx = None;
                        for (k, &(rs, re, tok)) in tokens[ci + 1..].iter().enumerate() {
                            match tok {
                                "{" => bdepth += 1,
                                "}" => {
                                    bdepth -= 1;
                                    if bdepth == 0 {
                                        rb_idx = Some((ci + 1 + k, rs, re));
                                        break;
                                    }
                                }
                                "return" => {
                                    let is_bare = tokens
                                        .get(ci + 1 + k + 1)
                                        .is_some_and(|nxt| nxt.2 == "}" || source[re..nxt.0].contains('\n'));
                                    if is_bare {
                                        edits.push((rs..re, "return 0".to_string()));
                                    }
                                }
                                _ => {}
                            }
                        }
                        if let Some((rbi, rbs, _)) = rb_idx {
                            let body_tail = source[lb_end..rbs].trim_end();
                            let last_line = body_tail.lines().last().map(str::trim_start).unwrap_or("");
                            let already_returns = last_line == "return" || last_line.starts_with("return ");
                            if !already_returns && rbi > 0 {
                                edits.push((rbs..rbs, "    return 0\n".to_string()));
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    for (index, &(start, end, token)) in tokens.iter().enumerate() {
        // Keep a multiline source literal's original value while giving
        // the package grammar a single-line spelling.
        if token.starts_with('"') && token.ends_with('"') && token.contains(['\r', '\n']) {
            let mut literal = String::with_capacity(token.len());
            let mut escaped = false;
            for character in token.chars() {
                match character {
                    '\r' | '\n' => {
                        if !escaped {
                            literal.push('\\');
                        }
                        literal.push(if character == '\r' { 'r' } else { 'n' });
                    }
                    character => literal.push(character),
                }
                escaped = character == '\\' && !escaped;
            }
            edits.push((start..end, literal));
            continue;
        }
        let private_type = match token {
            "UploadRequest" if has_upload => Some((UPLOAD_REQUEST, "upload_resources")),
            "UploadSession" if has_upload => Some((UPLOAD_SESSION, "upload_resources")),
            "UploadReceipt" if has_upload => Some((UPLOAD_RECEIPT, "upload_resources")),
            "FileResponse" if has_file => Some((FILE_RESPONSE, "file_response")),
            _ => None,
        };
        if let Some((private_type, operation)) = private_type {
            let previous = index.checked_sub(1).and_then(|index| tokens.get(index));
            if previous.is_some_and(|token| token.2 == "type") {
                return Err(format!("ACE/AV resource type {token} is reserved"));
            }
            imports.insert(private_type.to_string());
            used.insert(operation);
            edits.push((start..end, private_type.to_string()));
            continue;
        }
        if token == "use" {
            if let Some([(module_start, _, "auto"), (_, _, "."), (_, module_end, "env"), (_, _, ":")]) =
                tokens.get(index + 1..index + 5)
            {
                used.insert("env_get");
                edits.push((*module_start..*module_end, MODULE.to_string()));
            }
        }
        if token == "type"
            && tokens
                .get(index + 2..index + 4)
                .is_some_and(|items| items[0].2 == "=" && items[1].2 == "{")
        {
            let (start, end, _) = tokens[index + 2];
            edits.push((start..end, String::new()));
            let mut depth = 1;
            for (offset, &(start, end, token)) in tokens[index + 4..].iter().enumerate() {
                match token {
                    "{" => depth += 1,
                    "}" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    ":" if depth == 1 => {
                        edits.push((start..end, " ".to_string()));
                        if let Some(&(start, end, "str")) = tokens.get(index + 5 + offset) {
                            edits.push((start..end, "Str".to_string()));
                        }
                    }
                    _ => {}
                }
            }
        }
        if matches!(token, "let" | "var")
            && tokens.get(index + 2).is_some_and(|item| item.2 == "list")
        {
            let (start, end, _) = tokens[index + 2];
            edits.push((start..end, "List".to_string()));
        }
        let previous = index.checked_sub(1).and_then(|index| tokens.get(index));
        if previous.is_some_and(|item| matches!(item.2, "." | "fn")) {
            continue;
        }
        let Some(next) = tokens.get(index + 1).map(|item| item.2) else {
            continue;
        };
        let (callee, end) = match next {
            "(" => (token.to_owned(), end),
            "." if tokens.get(index + 3).is_some_and(|item| item.2 == "(") => (
                format!("{token}.{}", tokens[index + 2].2),
                tokens[index + 2].1,
            ),
            _ => continue,
        };
        // Bare diff names may also be functions declared by this unit, including
        // the public API function calling a same-named operation in a sibling.
        let Some(&(_, name, _, _)) = OPERATIONS
            .iter()
            .find(|(legacy, _, _, _)| *legacy == callee)
        else {
            continue;
        };
        if (name.starts_with("upload_") && !has_upload) || (name == "file_response" && !has_file) {
            continue;
        }
        if !callee.contains('.')
            && tokens
                .windows(2)
                .any(|pair| pair[0].2 == "fn" && pair[1].2 == callee)
        {
            continue;
        }
        used.insert(name);
        if legacy_module_member(&callee).is_none() {
            imports.insert(format!("__desktop_av_{name}"));
            edits.push((start..end, format!("__desktop_av_{name}")));
        }
    }
    if edits.is_empty() {
        return Ok(source.to_string());
    }
    edits.sort_by_key(|(span, _)| span.start);
    let mut source = source.to_string();
    for (span, replacement) in edits.into_iter().rev() {
        source.replace_range(span, &replacement);
    }
    if imports.is_empty() {
        return Ok(source);
    }
    Ok(format!(
        "use {MODULE}: {}\n{source}",
        imports.into_iter().collect::<Vec<_>>().join(", ")
    ))
}

fn legacy_module_member(callee: &str) -> Option<(&str, &str)> {
    if callee.starts_with("http.") || callee == "fs.write" {
        return callee.split_once('.');
    }
    None
}

/// Expose compatibility operations as ordinary package modules so lookups
/// still honor explicit imports, local receivers, and existing sibling files.
pub(super) fn legacy_module(
    module: &str,
    exists: bool,
    used: &mut BTreeSet<&'static str>,
) -> Option<String> {
    let mut source = String::new();
    for &(callee, name, _, _) in OPERATIONS {
        let Some((namespace, member)) = legacy_module_member(callee) else {
            continue;
        };
        if namespace != module || !used.contains(name) {
            continue;
        }
        if exists {
            used.remove(name);
        } else {
            writeln!(source, "pub use {MODULE}.__desktop_av_{name} as {member}").unwrap();
        }
    }
    (!source.is_empty()).then_some(source)
}

pub(super) fn bindings(used: &BTreeSet<&str>) -> String {
    let mut source = String::new();
    if used.contains("upload_resources") {
        for resource in [UPLOAD_REQUEST, UPLOAD_SESSION, UPLOAD_RECEIPT] {
            writeln!(source, "pub type {resource} {{ handle int }}\n").unwrap();
        }
    }
    if used.contains("file_response") {
        writeln!(source, "pub type {FILE_RESPONSE} {{ handle int }}\n").unwrap();
    }
    if used.contains("env_get") {
        source.push_str("pub fn get(name str) str {\n    return Env.get(name)\n}\n\n");
    }
    if used.iter().any(|name| name.starts_with("http_")) {
        source.push_str(
            "pub type __DesktopAvHttpReply {\n    code int\n    payload Str\n    fn status() int { return .code }\n    fn body() Str { return .payload.clone() }\n}\n\n",
        );
    }
    if used.contains("sys_processes") {
        source.push_str(
            "pub type __DesktopAvProc {\n    pid int\n    name Str\n    cpu float\n    mem_mb int\n    disk_kbs float\n    net_kbs float\n    status Str\n    user Str\n}\n\n",
        );
    }
    if used.contains("sys_disks") {
        source.push_str(
            "pub type __DesktopAvDisk {\n    name Str\n    mount Str\n    total_mb int\n    avail_mb int\n}\n\n",
        );
    }
    if used.contains("sys_users") {
        source.push_str("pub type __DesktopAvUser {\n    name Str\n}\n\n");
    }
    let operations = OPERATIONS.iter().map(|operation| (operation, false)).chain(
        terminal::OPERATIONS.iter().map(|operation| (operation, true)),
    );
    for (&(symbol, name, parameters, result), imported_terminal) in operations {
        if !used.contains(name) {
            continue;
        }
        let body_json = if parameters.trim().is_empty() {
            "\"{}\"".to_string()
        } else {
            let fields = parameters
                .split(", ")
                .map(|parameter| {
                    let (param_name, param_type) = parameter.split_once(' ').unwrap();
                    let value = if matches!(param_type, UPLOAD_REQUEST | UPLOAD_SESSION) {
                        format!("{param_name}.handle")
                    } else {
                        param_name.to_string()
                    };
                    format!("{param_name}: {value}")
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("json.stringify({{{fields}}})")
        };
        let request = format!("Http.post_json(\"{PREFIX}{name}\", {body_json})");
        let binding = if imported_terminal {
            symbol.to_string()
        } else {
            format!("__desktop_av_{name}")
        };
        if result == "void" {
            writeln!(
                source,
                "pub fn {binding}({parameters}) int {{\n    {request}\n    return 0\n}}\n"
            )
            .unwrap();
            continue;
        }
        let conversion = if matches!(result, UPLOAD_SESSION | UPLOAD_RECEIPT | FILE_RESPONSE) {
            format!("let handle int = response\n    return {result} {{ handle: handle }}")
        } else {
            format!("let result {result} = response\n    return result")
        };
        writeln!(
            source,
            "pub fn {binding}({parameters}) {result} {{\n    let response = json.parse({request})\n    {conversion}\n}}\n"
        )
        .unwrap();
    }
    source
}

type Reply = Result<String, HttpFailure>;

enum HostJob {
    Ready(Reply),
    Network(std::thread::JoinHandle<Reply>),
}

#[derive(Default)]
pub(super) struct Host {
    next: u64,
    jobs: HashMap<u64, HostJob>,
    terminal: std::sync::Arc<std::sync::Mutex<terminal::Sessions>>,
    uploads: uploads::Uploads,
    pub(super) files: files::Files,
}

impl Host {
    pub(super) fn for_request(&self) -> Self {
        Self {
            terminal: self.terminal.clone(),
            ..Self::default()
        }
    }

    pub(super) fn begin_upload(&mut self, request: &ProxyRequest) -> Result<i32, String> {
        self.uploads.begin(request)
    }

    pub(super) fn finish_upload(
        &mut self,
        response: Result<String, String>,
    ) -> Result<ProxyReply, String> {
        self.uploads.finish(response)
    }
}

impl HttpProvider for Host {
    fn http_start(&mut self, verb: &str, url: &str, body: Option<&str>) -> u64 {
        self.next += 1;
        let request = if verb == "auto.http.post-json.v1" {
            url.strip_prefix(PREFIX).zip(body).and_then(|(operation, body)| {
                serde_json::from_str(body).ok().map(|value| (operation, value))
            })
        } else {
            None
        };
        let job = match request {
            Some((operation, args)) if operation.starts_with("http_") || operation.starts_with("sys_") => {
                // Network requests and system sampling may outlive an AV
                // execution slice. Park the call until the worker returns.
                let operation = operation.to_owned();
                HostJob::Network(std::thread::spawn(move || host_reply(&operation, &args)))
            }
            Some((operation, args)) => {
                let value = if operation.starts_with("upload_") {
                    self.uploads.dispatch(operation, &args)
                } else if operation == "file_response" {
                    self.files.create(&args)
                } else if operation.starts_with("term_") {
                    self.terminal.lock().unwrap().dispatch(operation, &args)
                } else {
                    dispatch(operation, &args)
                };
                HostJob::Ready(value.map(|value| value.to_string()).ok_or_else(invalid_host_request))
            }
            None => HostJob::Ready(Err(invalid_host_request())),
        };
        self.jobs.insert(self.next, job);
        self.next
    }

    fn http_poll(&mut self, job: u64) -> Option<Reply> {
        if matches!(self.jobs.get(&job), Some(HostJob::Network(thread)) if !thread.is_finished()) {
            return None;
        }
        Some(match self.jobs.remove(&job)? {
            HostJob::Ready(reply) => reply,
            HostJob::Network(thread) => thread.join().unwrap_or_else(|_| {
                Err(HttpFailure::Request("ACE/AV backend HTTP worker stopped".into()))
            }),
        })
    }
}

fn invalid_host_request() -> HttpFailure {
    HttpFailure::Rejected("unknown or invalid ACE/AV backend host request".into())
}

fn host_reply(operation: &str, args: &Value) -> Reply {
    dispatch(operation, args)
        .map(|value| value.to_string())
        .ok_or_else(invalid_host_request)
}

fn dispatch(operation: &str, args: &Value) -> Option<Value> {
    use auto_text_core::diff::envelope::*;
    let text = |key: &str| args.get(key)?.as_str();
    let number = |key: &str| args.get(key)?.as_i64();
    let ctx = || {
        usize::try_from(number("ctx")?)
            .ok()
            .filter(|ctx| *ctx > 0)
            .or(Some(3))
    };
    let unsigned = |key| usize::try_from(number(key)?).ok();
    Some(match operation {
        "read_range" => {
            let path = text("path")?;
            let result = match (unsigned("offset"), unsigned("limit")) {
                (Some(offset), Some(limit)) if limit != 0 => {
                    fs::read_text_range(path, offset, limit)
                }
                _ => json!({"text": "", "total": -1, "next_offset": null}).to_string(),
            };
            json!(result)
        }
        "read_bytes" => json!(fs::read_bytes_list(text("path")?)),
        "write_bytes" => json!(fs::write_bytes_list(
            text("path")?,
            args.get("bytes")?.as_array()?.clone()
        )),
        "fs_read_text" => json!(std::fs::read_to_string(text("path")?).unwrap_or_default()),
        "fs_write_text" => json!(fs::write(text("path")?, text("content")?)),
        "http_get" => http_reply(http::get(text("url")?)),
        "http_delete" => http_reply(http::delete(text("url")?)),
        "http_post" => http_reply(http::post(text("url")?, text("body")?)),
        "http_post_json_reply" => http_reply(
            http::request("POST", text("url")?)
                .header("Content-Type", "application/json")
                .body(text("body")?)
                .timeout(5_000)
                .send(),
        ),
        "http_put" => http_reply(http::put(text("url")?, text("body")?)),
        "http_put_json" => http_reply(
            http::request("PUT", text("url")?)
                .header("Content-Type", "application/json")
                .body(text("body")?)
                .send(),
        ),
        "json_keys" => match serde_json::from_str::<Value>(text("object")?) {
            Ok(Value::Object(object)) => json!(object.into_iter().map(|(name, _)| name).collect::<Vec<_>>()),
            _ => json!([]),
        },
        "local_data_dir" => json!(dirs::data_local_dir()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()),
        "http_post_json" => {
            let response = auto_native_std::http::request("POST", text("url")?)
                .header("Content-Type", "application/json")
                .body(text("body")?)
                .send();
            json!(String::from_utf8_lossy(&response.body_bytes()))
        }
        "fs_session_root" => json!(""),
        "fs_session_list" => json!(""),
        "fs_session_mutate" => json!(false),
        "file_size" => json!(fs::file_size(text("path")?)),
        "file_sha256" => json!(auto_native_std::hash::try_file_sha256(text("path")?).unwrap_or_default()),
        "local_timestamp" => json!(chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()),
        "dir_names" => json!(fs::dir_names(text("path")?)),
        "read_dir" => {
            let Ok(entries) = std::fs::read_dir(text("path")?) else {
                return Some(json!(""));
            };
            let mut names: Vec<_> = entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            json!(serde_json::to_string(&names).ok()?)
        }
        "canonical" => json!(canonical_file_path(text("path")?)),
        "file_join" => json!(Path::new(text("path")?).join(text("child")?).to_string_lossy()),
        "file_parent" => json!(Path::new(text("path")?).parent().map(Path::to_string_lossy).unwrap_or_default()),
        "file_ext" => json!(Path::new(text("path")?).extension().map(|part| part.to_string_lossy()).unwrap_or_default()),
        "mtime" => json!(std::fs::metadata(text("path")?)
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|time| time.as_secs().min(i32::MAX as u64) as i32)
            .unwrap_or_default()),
        "walk" => {
            let mut paths = Vec::new();
            walk(Path::new(text("path")?), &mut paths);
            json!(serde_json::to_string(&paths).ok()?)
        }
        "is_dir" => json!(fs::is_dir(text("path")?)),
        "create_dir" => json!(fs::create_dir(text("path")?)),
        "copy_tree" => json!(fs::copy_recursive(text("src")?, text("dst")?)),
        "rename" => json!(std::fs::rename(text("src")?, text("dst")?).is_ok()),
        "remove_dir" => json!(fs::remove_dir(text("path")?)),
        "remove_dir_all" => json!(std::fs::remove_dir_all(text("path")?).is_ok()),
        "delete" => json!(fs::delete(text("path")?)),
        "fs_open_default" => json!(open_default_file(text("path")?)),
        "sys_cpu_usage" => json!(sys::cpu_usage()),
        "sys_cpu_count" => json!(sys::cpu_count()),
        "sys_cpu_brand" => json!(sys::cpu_brand()),
        "sys_mem_used_mb" => json!(sys::mem_used_mb()),
        "sys_mem_total_mb" => json!(sys::mem_total_mb()),
        "sys_net_sent_kbs" => json!(sys::net_sent_kbs()),
        "sys_net_recv_kbs" => json!(sys::net_recv_kbs()),
        "sys_os_name" => json!(sys::os_name()),
        "sys_os_version" => json!(sys::os_version()),
        "sys_kernel_version" => json!(sys::kernel_version()),
        "sys_hostname" => json!(sys::hostname()),
        "sys_uptime_s" => json!(sys::uptime_s()),
        "sys_cpu_core_usage" => {
            let idx = unsigned("index").unwrap_or(0) as i32;
            json!(sys::cpu_core_usage(idx))
        }
        "sys_processes" => json!(sys::processes()),
        "sys_disks" => json!(sys::disks()),
        "sys_users" => json!(sys::users()),
        "sys_kill" => json!(sys::kill(number("pid")? as i32)),
        "image_open_session" => json!(auto_media_core::image_pipeline::global_media_runtime()
            .open_session(text("path")?)),
        "image_snapshot" => json!(auto_media_core::image_pipeline::global_media_runtime()
            .session_snapshot(text("session")?)),
        "image_current_uri" => json!(auto_media_core::image_pipeline::global_media_runtime()
            .session_uri(text("session")?)),
        "image_names" => json!(auto_media_core::image_pipeline::global_media_runtime()
            .session_names(text("session")?)),
        "image_navigate" => json!(auto_media_core::image_pipeline::global_media_runtime()
            .navigate_session(text("session")?, number("delta")? as i32)),
        "image_request_view" => json!(auto_media_core::image_pipeline::global_media_runtime()
            .request_view(
                text("session")?,
                number("index")? as i32,
                number("viewport_width")? as i32,
                number("viewport_height")? as i32,
                number("quality")? as i32,
            )),
        "image_close_session" => json!(auto_media_core::image_pipeline::global_media_runtime()
            .close_session(text("session")?)),
        "image_session_stats" => json!(auto_media_core::image_pipeline::global_media_runtime()
            .session_stats(text("session")?)),
        "regex_test" => json!(re::test(text("text")?, text("pattern")?)),
        "regex_replace" => json!(re::replace(
            text("text")?,
            text("pattern")?,
            text("replacement")?,
            text("flags")?
        )),
        "diff_files" => json!(diff_files_envelope_from_paths(
            text("a")?,
            text("b")?,
            ctx()?
        )),
        "diff_files_window" => json!(diff_files_envelope_from_paths_window(
            text("a")?,
            text("b")?,
            ctx()?,
            unsigned("offset").unwrap_or(0),
            unsigned("limit").unwrap_or(0)
        )),
        "diff_dirs" => json!(diff_dirs_envelope(text("a")?, text("b")?)),
        _ => return None,
    })
}

fn http_reply(response: http::Response) -> Value {
    json!({
        "code": response.status_code(),
        "payload": String::from_utf8_lossy(&response.body_bytes()),
    })
}

/// Restricted desktop file opener for checked AV backends (PLAN-1445).
/// Never exposes generic command execution or shell interpolation.
/// Returns: 0=requested, 1=invalid/missing/non-regular/symlink target,
///          2=opener unavailable/failed to spawn, 3=no desktop display.
pub(crate) fn open_default_file(path: &str) -> i32 {
    if path.is_empty() || path.contains('\0') {
        return 1;
    }
    let raw = Path::new(path);
    let Ok(meta) = std::fs::symlink_metadata(raw) else {
        return 1;
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return 1;
    }
    let Ok(canonical) = std::fs::canonicalize(raw) else {
        return 1;
    };
    let Ok(cmeta) = std::fs::symlink_metadata(&canonical) else {
        return 1;
    };
    if cmeta.file_type().is_symlink() || !cmeta.is_file() {
        return 1;
    }
    open_default_canonical(&canonical)
}

#[cfg(target_os = "linux")]
fn open_default_canonical(canonical: &Path) -> i32 {
    let has_display = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    if !has_display {
        return 3;
    }
    match std::process::Command::new("xdg-open").arg(canonical).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            0
        }
        Err(_) => 2,
    }
}

#[cfg(windows)]
fn open_default_canonical(canonical: &Path) -> i32 {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let mut path_str = canonical.to_string_lossy().into_owned();
    if let Some(unc) = path_str.strip_prefix(r"\\?\UNC\") {
        path_str = format!(r"\\{unc}");
    } else if let Some(dos) = path_str.strip_prefix(r"\\?\") {
        if dos.as_bytes().get(1) == Some(&b':') {
            path_str = dos.to_owned();
        }
    }
    let mut wide: Vec<u16> = std::ffi::OsStr::new(&path_str).encode_wide().collect();
    if wide.contains(&0) {
        return 1;
    }
    wide.push(0);
    let result = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR::from_raw(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 { 0 } else { 2 }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn open_default_canonical(_canonical: &Path) -> i32 {
    2
}

fn canonical_file_path(path: &str) -> String {
    let Ok(path) = Path::new(path).canonicalize() else {
        return String::new();
    };
    let text = path.to_string_lossy();
    #[cfg(windows)]
    {
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}");
        }
        if let Some(dos) = text.strip_prefix(r"\\?\") {
            if dos.as_bytes().get(1) == Some(&b':') {
                return dos.to_owned();
            }
        }
    }
    text.into_owned()
}

fn walk(root: &Path, paths: &mut Vec<String>) {
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            paths.push(path.to_string_lossy().into_owned());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                directories.push(path);
            }
        }
    }
}

#[cfg(test)]
mod open_default_tests {
    use super::open_default_file;
    #[cfg(target_os = "linux")]
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn open_default_rejects_invalid_missing_dir_and_symlink() {
        let base = std::env::temp_dir().join(format!(
            "plan1445-open-default-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("中文 空格 '引号'.txt");
        std::fs::write(&file, b"hello").unwrap();

        assert_eq!(open_default_file(""), 1);
        assert_eq!(open_default_file("bad\0path"), 1);
        assert_eq!(open_default_file(&base.join("missing.txt").to_string_lossy()), 1);
        assert_eq!(open_default_file(&base.to_string_lossy()), 1);

        #[cfg(target_os = "linux")]
        {
            let link = base.join("sym.txt");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert_eq!(open_default_file(&link.to_string_lossy()), 1);

            // Helper runs only when tests mutate process env serially inside this single test.
            let orig_display = std::env::var_os("DISPLAY");
            let orig_wayland = std::env::var_os("WAYLAND_DISPLAY");
            let orig_path = std::env::var_os("PATH");

            // Unset displays -> code 3.
            std::env::remove_var("DISPLAY");
            std::env::remove_var("WAYLAND_DISPLAY");
            assert_eq!(open_default_file(&file.to_string_lossy()), 3);

            // Missing xdg-open in isolated PATH -> code 2.
            std::env::set_var("DISPLAY", ":999");
            let empty_bin = base.join("empty-bin");
            std::fs::create_dir_all(&empty_bin).unwrap();
            std::env::set_var("PATH", &empty_bin);
            assert_eq!(open_default_file(&file.to_string_lossy()), 2);

            // Fake xdg-open receives exact path as single verbatim argument -> code 0.
            let fake_bin = base.join("fake-bin");
            let log = base.join("received.bin");
            std::fs::create_dir_all(&fake_bin).unwrap();
            let opener = fake_bin.join("xdg-open");
            std::fs::write(
                &opener,
                format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", log.display()),
            )
            .unwrap();
            std::fs::set_permissions(&opener, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::env::set_var("PATH", &fake_bin);
            assert_eq!(open_default_file(&file.to_string_lossy()), 0);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while !log.exists() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert_eq!(
                std::fs::read_to_string(&log).unwrap(),
                std::fs::canonicalize(&file).unwrap().to_string_lossy()
            );

            match orig_display {
                Some(v) => std::env::set_var("DISPLAY", v),
                None => std::env::remove_var("DISPLAY"),
            }
            match orig_wayland {
                Some(v) => std::env::set_var("WAYLAND_DISPLAY", v),
                None => std::env::remove_var("WAYLAND_DISPLAY"),
            }
            match orig_path {
                Some(v) => std::env::set_var("PATH", v),
                None => std::env::remove_var("PATH"),
            }
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
