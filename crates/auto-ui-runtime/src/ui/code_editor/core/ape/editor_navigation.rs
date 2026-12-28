//! Translate AutoParser (UTF-8 byte), LSP (UTF-16 code unit) and editor
//! (Unicode scalar) positions at a single boundary. Never remove the leading
//! '/' from a POSIX location or decode '%' in a raw in-process index key.
use super::super::{
    ape_parser,
    rope::{Rope, RopeSnapshot},
};
use super::{editor_lsp, CodeEditorCore};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub(super) fn char_to_byte(snapshot: &RopeSnapshot, line: usize, col: usize) -> Option<usize> {
    let offset = snapshot.point_to_byte(line, col)?;
    Some(offset.checked_sub(snapshot.line_start_byte(line))?)
}

fn columns(
    snapshot: &RopeSnapshot,
    line: usize,
    offset: usize,
    external: bool,
) -> Option<(usize, usize)> {
    if line >= snapshot.line_count() {
        return None;
    }
    let raw = snapshot.line(line);
    let row = raw.trim_end_matches(['\r', '\n']);
    if external {
        let mut units = 0;
        let mut chars = 0;
        for c in row.chars() {
            if units == offset {
                break;
            }
            units += c.len_utf16();
            chars += 1;
            if units > offset {
                return None;
            }
        }
        (units == offset).then_some((chars, units))
    } else {
        let prefix = row.get(..offset)?;
        Some((prefix.chars().count(), prefix.encode_utf16().count()))
    }
}

fn project_position(
    snapshot: &RopeSnapshot,
    pos: &mut Value,
    external: bool,
) -> Option<(usize, usize)> {
    let line = usize::try_from(pos["line"].as_u64()?).ok()?;
    let offset = usize::try_from(pos["character"].as_u64()?).ok()?;
    let (column, units) = columns(snapshot, line, offset, external)?;
    pos["character"] = json!(units);
    Some((line, column))
}

fn project_symbols(
    nodes: &mut [Value],
    rows: &mut Vec<Value>,
    snapshot: &RopeSnapshot,
    external: bool,
    level: usize,
) {
    for symbol in nodes {
        if rows.len() >= auto_ape::MAX_OUTLINE_ITEMS {
            return;
        }
        for pos in ["start", "end"] {
            project_position(snapshot, &mut symbol["range"][pos], external);
        }
        let anchor = project_position(snapshot, &mut symbol["selection_range"]["start"], external);
        project_position(snapshot, &mut symbol["selection_range"]["end"], external);
        if let Some((line, column)) = anchor {
            rows.push(json!({"title":symbol["name"],"level":level,"line":line,"column":column}));
        }
        if let Some(nested) = symbol["children"].as_array_mut() {
            project_symbols(nested, rows, snapshot, external, level + 1);
        }
    }
}

fn local_path(uri: &str, external: bool) -> Option<PathBuf> {
    let raw = uri.strip_prefix("file://")?;
    if !raw.starts_with('/') || raw.starts_with("//") {
        return None;
    }
    #[cfg(windows)]
    let raw = raw.strip_prefix('/')?;
    let path = if external {
        urlencoding::decode(raw).ok()?.into_owned()
    } else {
        raw.to_owned()
    };
    let path = PathBuf::from(path);
    path.is_absolute().then_some(path)
}

fn disk_snapshot(path: &Path) -> Option<RopeSnapshot> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > ape_parser::MAX_APG_INCREMENTAL_BYTES as u64 {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    file.take((ape_parser::MAX_APG_INCREMENTAL_BYTES + 1) as u64)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() > ape_parser::MAX_APG_INCREMENTAL_BYTES {
        return None;
    }
    Some(Rope::from_str(&text).snapshot())
}

fn project_locations(
    locations: &mut Vec<Value>,
    workspace: &Path,
    current: &Path,
    snapshot: &RopeSnapshot,
    external: bool,
) {
    let mut snapshots: HashMap<PathBuf, RopeSnapshot> = HashMap::new();
    let mut budget = 16 * 1024 * 1024;
    let current = current
        .canonicalize()
        .unwrap_or_else(|_| current.to_owned());
    snapshots.insert(current.clone(), snapshot.clone());
    locations.retain_mut(|loc| {
        let Some(path) = loc["uri"]
            .as_str()
            .and_then(|uri| local_path(uri, external))
        else {
            return false;
        };
        let path = path.canonicalize().unwrap_or(path);
        if path != current && (workspace.as_os_str().is_empty() || !path.starts_with(workspace)) {
            return false;
        }
        if !snapshots.contains_key(&path) {
            if budget == 0 {
                return false;
            }
            let Some(snap) = editor_lsp::in_memory_snapshot(&path).or_else(|| disk_snapshot(&path))
            else {
                return false;
            };
            if snap.len_bytes() > budget {
                return false;
            }
            budget -= snap.len_bytes();
            snapshots.insert(path.clone(), snap);
        }
        let target = &snapshots[&path];
        let Some((line, column)) = project_position(target, &mut loc["range"]["start"], external)
        else {
            return false;
        };
        project_position(target, &mut loc["range"]["end"], external);
        let path_text = path.to_string_lossy().replace('\\', "/");
        loc["path"] = json!(path_text.strip_prefix("//?/").unwrap_or(&path_text));
        loc["line"] = json!(line);
        loc["column"] = json!(column);
        true
    });
}

pub(super) fn respond(
    core: &CodeEditorCore,
    key: &str,
    path: &str,
    workspace: &Path,
    query: editor_lsp::Query,
    remote: Option<Value>,
    revision: u64,
    local: impl FnOnce() -> String,
) -> String {
    let pending = remote.as_ref().is_some_and(Value::is_null);
    let mut response = match remote {
        Some(value) if value["ok"] == true => value,
        other => {
            let mut fallback: Value = serde_json::from_str(&local())
                .unwrap_or_else(|_| json!({"ok":false,"err":"invalid response"}));
            if let Some(value) = other {
                fallback["lsp_error"] = value["err"].clone();
                if matches!(query, editor_lsp::Query::Format(..)) {
                    fallback["err"] = if pending {
                        json!("")
                    } else {
                        value["err"].clone()
                    };
                }
            }
            fallback
        }
    };
    if core.is_disposed()
        || core.revision() != revision
        || response["revision"].as_u64().is_some_and(|n| n != revision)
    {
        return unavailable("stale document", key, path, revision);
    }
    // Missing members trap on AV field access, even with a ?? default.
    if !response["source"].is_string() {
        response["source"] = json!("none");
    }
    if !response["err"].is_string() {
        response["err"] = json!("");
    }
    let external = response["source"] == "lsp";
    response["pending"] = json!(pending);
    response["key"] = json!(key);
    response["file_path"] = json!(path);
    response["revision"] = json!(revision);
    let snapshot = core.doc_snapshot();
    match query {
        editor_lsp::Query::Symbols => {
            let mut rows = Vec::new();
            if let Some(symbols) = response["symbols"].as_array_mut() {
                project_symbols(symbols, &mut rows, &snapshot, external, 1);
            }
            if rows.is_empty() {
                if let Some(outline) = response["outline"].as_array() {
                    for entry in outline {
                        if let Some(byte) = entry["start"]
                            .as_u64()
                            .filter(|n| *n <= snapshot.len_bytes() as u64)
                        {
                            let (line, column) = snapshot.byte_to_point(byte as usize);
                            rows.push(json!({"title":entry["title"],"level":entry["level"],"line":line,"column":column}));
                        }
                    }
                }
            }
            response["rows"] = json!(rows);
        }
        editor_lsp::Query::Navigate(..) => {
            if !response["locations"].is_array() {
                response["locations"] = json!([]);
            }
            if let Some(locs) = response["locations"].as_array_mut() {
                project_locations(locs, workspace, Path::new(path), &snapshot, external);
            }
            response["hover_text"] =
                json!(response["hover"]["signature"].as_str().unwrap_or_default());
        }
        editor_lsp::Query::Format(..) => {}
    }
    response.to_string()
}

pub(super) fn unavailable(error: &str, key: &str, path: &str, revision: u64) -> String {
    json!({"ok":false,"err":error,"key":key,"file_path":path,"source":"none","revision":revision,
        "pending":false,"edits":[],"locations":[],"rows":[],"symbols":[],"outline":[],"hover_text":""}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan039_unicode_crlf_and_recursive_navigation() {
        let text = "class A {\r\n中文😀fn demo() {}\r\n}\r\n";
        let snapshot = Rope::from_str(text).snapshot();
        let byte = char_to_byte(&snapshot, 1, 6).unwrap();
        assert_eq!(byte, 13);
        assert_eq!(columns(&snapshot, 1, byte, false), Some((6, 7)));
        assert_eq!(columns(&snapshot, 1, 7, true), Some((6, 7)));
        assert_eq!(columns(&snapshot, 1, 3, true), None);
        assert_eq!(columns(&snapshot, 1, 7, false), None);
        let range = |line, col| json!({"start":{"line":line,"character":col},"end":{"line":line,"character":col+1}});
        let mut symbols = vec![json!({
            "name":"A","range":range(0,0),"selection_range":range(0,6),
            "children":[{"name":"demo","range":range(1,10),"selection_range":range(1,13),"children":[]}]
        })];
        let mut rows = Vec::new();
        project_symbols(&mut symbols, &mut rows, &snapshot, false, 1);
        assert_eq!(
            rows[1],
            json!({"title":"demo","level":2,"line":1,"column":6})
        );
        assert_eq!(
            symbols[0]["children"][0]["selection_range"]["start"]["character"],
            7
        );
        let mut remote = Vec::new();
        project_symbols(&mut symbols, &mut remote, &snapshot, true, 1);
        assert_eq!(rows, remote);
    }

    #[test]
    fn plan039_route_encoded_and_raw_targets_only_in_bound_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let a = root.join("workspace A");
        let b = root.join("workspace B");
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let src = a.join("current.at");
        let target = a.join("中文 # %32.at");
        let other = b.join("shadow.at");
        for path in [&target, &other] {
            std::fs::write(path, "\r\n名字😀fn demo(){}").unwrap();
        }
        let snapshot = Rope::from_str("demo()").snapshot();
        for external in [false, true] {
            let location = |p: &Path| {
                let uri = if external {
                    auto_ape::lsp::encoded_file_uri(p)
                } else {
                    auto_ape::path_to_file_uri(p)
                };
                let col = if external { 7 } else { 13 };
                json!({"uri":uri,"range":{"start":{"line":1,"character":col},"end":{"line":1,"character":col+4}}})
            };
            let mut locs = vec![location(&other), location(&target)];
            project_locations(&mut locs, &a, &src, &snapshot, external);
            assert_eq!(locs.len(), 1);
            assert_eq!(locs[0]["column"], 6);
            assert_eq!(locs[0]["line"], 1);
            assert!(locs[0]["path"]
                .as_str()
                .unwrap()
                .ends_with("/中文 # %32.at"));
            assert_eq!(locs[0]["range"]["start"]["character"], 7);
        }
    }
}
