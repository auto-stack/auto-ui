//! Host operations that predate the checked package standard library. The
//! request channel is private to the AV worker and has no network transport.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use ace_av_core::http_client::{HttpFailure, HttpProvider};
use ace_core::source::cst::packages_age_grammar;
use ace_syntax_runtime::{
    lexer::lex_all,
    snapshot::{PageStore, Snapshot},
};
use auto_host_runtime::a2r_std::{fs, re};
use serde_json::{json, Value};

type Operation = (&'static str, &'static str, &'static str, &'static str);
const OPERATIONS: &[Operation] = &[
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
    ("fs.metadata", "file_size", "path str", "int"),
    ("fs.list_dir", "walk", "path str", "str"),
    ("fs.is_dir", "is_dir", "path str", "bool"),
    ("fs.copy_recursive", "copy_tree", "src str, dst str", "bool"),
    ("fs.remove_dir", "remove_dir", "path str", "bool"),
    ("fs.delete", "delete", "path str", "int"),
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

pub(super) fn adapt(source: &str, used: &mut BTreeSet<&'static str>) -> Result<String, String> {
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
    for (index, &(start, end, token)) in tokens.iter().enumerate() {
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
        if !callee.contains('.')
            && tokens
                .windows(2)
                .any(|pair| pair[0].2 == "fn" && pair[1].2 == callee)
        {
            continue;
        }
        imports.insert(format!("__desktop_av_{name}"));
        used.insert(name);
        edits.push((start..end, format!("__desktop_av_{name}")));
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

pub(super) fn bindings(used: &BTreeSet<&str>) -> String {
    let mut source = String::new();
    for &(_, name, parameters, result) in OPERATIONS {
        if !used.contains(name) {
            continue;
        }
        let fields = parameters
            .split(", ")
            .map(|parameter| {
                let (name, _) = parameter.split_once(' ').unwrap();
                format!("{name}: {name}")
            })
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(source, "pub fn __desktop_av_{name}({parameters}) {result} {{\n    let response = json.parse(Http.post_json(\"{PREFIX}{name}\", json.stringify({{{fields}}})))\n    let result {result} = response\n    return result\n}}\n").unwrap();
    }
    source
}

#[derive(Default)]
pub(super) struct Host {
    next: u64,
    replies: HashMap<u64, Result<String, HttpFailure>>,
}

impl HttpProvider for Host {
    fn http_start(&mut self, verb: &str, url: &str, body: Option<&str>) -> u64 {
        self.next += 1;
        let reply = if verb == "auto.http.post-json.v1" {
            url.strip_prefix(PREFIX)
                .zip(body)
                .and_then(|(operation, body)| {
                    serde_json::from_str(body)
                        .ok()
                        .map(|value| (operation, value))
                })
                .and_then(|(operation, value)| dispatch(operation, &value))
                .map(|value| value.to_string())
        } else {
            None
        };
        self.replies.insert(
            self.next,
            reply.ok_or_else(|| {
                HttpFailure::Rejected("unknown or invalid ACE/AV backend host request".into())
            }),
        );
        self.next
    }

    fn http_poll(&mut self, job: u64) -> Option<Result<String, HttpFailure>> {
        self.replies.remove(&job)
    }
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
        "file_size" => json!(fs::file_size(text("path")?)),
        "walk" => {
            let mut paths = Vec::new();
            walk(Path::new(text("path")?), &mut paths);
            json!(serde_json::to_string(&paths).ok()?)
        }
        "is_dir" => json!(fs::is_dir(text("path")?)),
        "copy_tree" => json!(fs::copy_recursive(text("src")?, text("dst")?)),
        "remove_dir" => json!(fs::remove_dir(text("path")?)),
        "delete" => json!(fs::delete(text("path")?)),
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
