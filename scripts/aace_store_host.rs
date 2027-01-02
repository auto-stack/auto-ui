// Transient, checked handles shared by all AACE units of one Store dispatch.
// Only JSON values, never arena handles or callbacks, can leave a transaction.
use serde_json::{json, Value as V};
use std::cell::RefCell;

#[derive(Default)]
struct Arena {
    items: Vec<V>,
    slots: Vec<i32>,
    more: [i32; 32],
    steps: usize,
    failed: bool,
    focus: Option<String>,
    route: String,
    navigate: Option<String>,
    writes: Vec<(String, String)>,
    checkpoints: Vec<(Vec<V>, Vec<i32>, Option<String>, Option<String>, usize)>,
}

thread_local! {
    static ARENA: RefCell<Arena> = RefCell::new(Arena::default());
}

fn heap<R>(f: impl FnOnce(&mut Arena) -> R) -> R {
    ARENA.with(|a| f(&mut a.borrow_mut()))
}

fn text(v: &V) -> String {
    match v {
        V::String(s) => s.to_owned(),
        V::Null => String::new(),
        _ => v.to_string(),
    }
}

fn integer(v: &V) -> Option<i32> {
    v.as_i64()?.try_into().ok()
}

fn number(v: &V) -> Option<f64> {
    v.as_f64()
}

fn truthy(v: &V) -> bool {
    match v {
        V::Bool(b) => *b,
        V::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        V::String(s) => !s.is_empty(),
        V::Array(a) => !a.is_empty(),
        V::Object(m) => !m.is_empty(),
        V::Null => false,
    }
}

fn lookup<'a>(obj: &'a V, key: &V) -> Option<&'a V> {
    static NULL: V = V::Null;
    match (obj, key) {
        (V::Object(map), V::String(k)) => Some(map.get(k).unwrap_or(&NULL)),
        (V::Array(arr), V::Number(n)) => arr.get(n.as_u64()? as usize),
        _ => None,
    }
}

fn size(v: &V) -> Option<i32> {
    match v {
        V::Array(a) => a.len().try_into().ok(),
        V::String(s) => s.chars().count().try_into().ok(),
        _ => None,
    }
}

fn binary(op: i32, a: &V, b: &V) -> Option<V> {
    match op {
        20 => return Some(V::Bool(a.as_bool()? || b.as_bool()?)),
        21 => return Some(V::Bool(a.as_bool()? && b.as_bool()?)),
        22 => {
            if let (Some(x), Some(y)) = (number(a), number(b)) {
                return Some(V::Bool(x == y));
            }
            return Some(V::Bool(a == b));
        }
        23 => {
            if let (Some(x), Some(y)) = (number(a), number(b)) {
                return Some(V::Bool(x != y));
            }
            return Some(V::Bool(a != b));
        }
        28 if a.is_string() || b.is_string() => return Some(V::String(text(a) + &text(b))),
        24..=27 if a.is_string() && b.is_string() => {
            let (x, y) = (a.as_str()?, b.as_str()?);
            return Some(V::Bool(match op {
                24 => x < y,
                25 => x > y,
                26 => x <= y,
                27 => x >= y,
                _ => unreachable!(),
            }));
        }
        _ => {}
    }
    if let (Some(x), Some(y)) = (a.as_i64(), b.as_i64()) {
        return Some(match op {
            24 => V::Bool(x < y),
            25 => V::Bool(x > y),
            26 => V::Bool(x <= y),
            27 => V::Bool(x >= y),
            28 => V::from(x.checked_add(y)?),
            29 => V::from(x.checked_sub(y)?),
            30 => V::from(x.checked_mul(y)?),
            31 => V::from(x.checked_div(y)?),
            32 => V::from(x.checked_rem(y)?),
            _ => return None,
        });
    }
    let (x, y) = (number(a)?, number(b)?);
    let out = match op {
        24 => return Some(V::Bool(x < y)),
        25 => return Some(V::Bool(x > y)),
        26 => return Some(V::Bool(x <= y)),
        27 => return Some(V::Bool(x >= y)),
        28 => x + y,
        29 => x - y,
        30 => x * y,
        31 => {
            if y == 0.0 { return None; }
            x / y
        }
        32 => {
            if y == 0.0 { return None; }
            x % y
        }
        _ => return None,
    };
    if !out.is_finite() {
        return None;
    }
    Some(V::from(out))
}

fn scan_local_media() -> V {
    use auto_ui_runtime::ui::media_service;
    let env_root = std::env::var("AUTO_MEDIA_ROOT")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let effective = env_root.as_deref().or(MEDIA_ROOT);
    let Some(root) = media_service::resolve_root(effective) else {
        return json!({"entries": [], "root_missing": false});
    };
    if !root.exists() {
        return json!({"entries": [], "root_missing": true});
    }
    let index = media_service::index_directory(&root).unwrap_or_default();
    let entries: Vec<V> = index.entries.iter().enumerate().map(|(i, e)| {
        let (artist, song_title) = media_service::parse_artist_and_title(&e.name);
        let album = if e.rel_dir.is_empty() {
            "本地单曲".to_owned()
        } else {
            e.rel_dir.clone()
        };
        let abs = root.join(&e.relative_path).to_string_lossy().into_owned();
        json!({
            "id": e.id,
            "index": i + 1,
            "index_str": format!("{:02}", i + 1),
            "title": media_service::display_title(&e.name),
            "song_title": song_title,
            "artist": artist,
            "album": album,
            "is_liked": false,
            "name": e.name,
            "rel_dir": e.rel_dir,
            "relative_path": e.relative_path,
            "extension": e.extension,
            "bytes": e.bytes,
            "size_str": media_service::human_size(e.bytes),
            "url": abs,
            "audio_url": abs,
            "video_url": abs,
        })
    }).collect();
    json!({"entries": entries, "root_missing": false})
}

fn sys_op(sub: i32, arg: Option<&V>) -> Option<V> {
    use auto_native_std::sys;
    Some(match sub {
        0 => V::from(sys::cpu_usage()),
        1 => V::from(sys::cpu_count()),
        2 => V::String(sys::cpu_brand()),
        3 => V::from(sys::mem_used_mb()),
        4 => V::from(sys::mem_total_mb()),
        5 => V::from(sys::net_sent_kbs()),
        6 => V::from(sys::net_recv_kbs()),
        7 => V::String(sys::os_name()),
        8 => V::String(sys::os_version()),
        9 => V::String(sys::kernel_version()),
        10 => V::String(sys::hostname()),
        11 => V::from(sys::uptime_s()),
        12 => V::from(sys::cpu_core_usage(integer(arg?)?)),
        13 => serde_json::to_value(sys::processes()).ok()?,
        14 => serde_json::to_value(sys::disks()).ok()?,
        15 => serde_json::to_value(sys::users()).ok()?,
        16 => {
            let pid = integer(arg?)?;
            V::Bool(pid > 0 && sys::kill(pid))
        }
        _ => return None,
    })
}

fn store_canvas_scene(pts: &V, meta: &V, nodes: &V, edges: &V, labels: &V) -> auto_ui_runtime::ui::view::CanvasScene {
    use auto_ui_runtime::ui::view::{CanvasEdge, CanvasLabel, CanvasNode, CanvasScene, CanvasStroke};
    let to_strs = |v: &V| -> Vec<String> {
        v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default()
    };
    let pts_s = to_strs(pts);
    let meta_s = to_strs(meta);
    let mut strokes = Vec::with_capacity(pts_s.len());
    for (i, item) in pts_s.iter().enumerate() {
        if item.is_empty() { continue; }
        let points: Vec<(f32, f32)> = item.split('|').filter_map(|pair| {
            let (x, y) = pair.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        }).collect();
        if points.is_empty() { continue; }
        let m = meta_s.get(i).map(String::as_str).unwrap_or_default();
        let mut p = m.split(',');
        let color = p.next().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "#111827".to_owned());
        let width = p.next().and_then(|s| s.trim().parse().ok()).filter(|w| *w > 0.0).unwrap_or(3.0);
        let eraser = p.next().map(|s| s.trim() == "1" || s.trim().eq_ignore_ascii_case("true")).unwrap_or(false);
        strokes.push(CanvasStroke { points, color, width, eraser });
    }
    let mut out_nodes = Vec::new();
    for item in to_strs(nodes) {
        if item.is_empty() { continue; }
        let parts: Vec<&str> = item.split(',').map(str::trim).collect();
        if parts.len() < 5 || parts[0].is_empty() { continue; }
        let (Ok(x), Ok(y)) = (parts[1].parse::<f32>(), parts[2].parse::<f32>()) else { continue };
        let shape = if parts[3].eq_ignore_ascii_case("rect") { "rect" } else { "circle" }.to_owned();
        let color = if parts[4].is_empty() { "#3b82f6" } else { parts[4] }.to_owned();
        let (r, w, h) = if shape == "rect" {
            let w = parts.get(5).and_then(|s| s.parse::<f32>().ok()).unwrap_or(40.0);
            let h = parts.get(6).and_then(|s| s.parse::<f32>().ok()).unwrap_or(w);
            (None, Some(w), Some(h))
        } else {
            (Some(parts.get(5).and_then(|s| s.parse::<f32>().ok()).unwrap_or(16.0)), None, None)
        };
        out_nodes.push(CanvasNode { id: parts[0].to_owned(), x, y, shape, color, r, w, h });
    }
    let mut out_edges = Vec::new();
    for item in to_strs(edges) {
        if item.is_empty() { continue; }
        let parts: Vec<&str> = item.split(',').map(str::trim).collect();
        if parts.len() < 4 { continue; }
        let (Ok(x1), Ok(y1), Ok(x2), Ok(y2)) = (parts[0].parse(), parts[1].parse(), parts[2].parse(), parts[3].parse()) else { continue };
        let color = parts.get(4).copied().filter(|s| !s.is_empty()).unwrap_or("#64748b").to_owned();
        let width = parts.get(5).and_then(|s| s.parse().ok()).filter(|w| *w > 0.0).unwrap_or(2.0);
        out_edges.push(CanvasEdge { x1, y1, x2, y2, color, width });
    }
    let mut out_labels = Vec::new();
    for item in to_strs(labels) {
        if item.is_empty() { continue; }
        let parts: Vec<&str> = item.split(',').map(str::trim).collect();
        if parts.len() < 3 || parts[2].is_empty() { continue; }
        let (Ok(x), Ok(y)) = (parts[0].parse(), parts[1].parse()) else { continue };
        let color = parts.get(3).copied().filter(|s| !s.is_empty()).unwrap_or("#0f172a").to_owned();
        let size = parts.get(4).and_then(|s| s.parse().ok()).filter(|s| *s > 0.0).unwrap_or(12.0);
        out_labels.push(CanvasLabel { x, y, text: parts[2].to_owned(), color, size });
    }
    CanvasScene { strokes, nodes: out_nodes, edges: out_edges, labels: out_labels }
}

struct ImageSession {
    files: Vec<std::path::PathBuf>,
    index: usize,
    requests: usize,
}

fn image_sessions() -> &'static std::sync::Mutex<(u64, std::collections::HashMap<String, ImageSession>)> {
    static SESS: std::sync::OnceLock<std::sync::Mutex<(u64, std::collections::HashMap<String, ImageSession>)>> =
        std::sync::OnceLock::new();
    SESS.get_or_init(|| std::sync::Mutex::new((0, std::collections::HashMap::new())))
}

fn image_session_op(sub: i32, a: Option<&V>, b: Option<&V>, c: Option<&V>) -> Option<V> {
    let mut guard = image_sessions().lock().unwrap_or_else(|e| e.into_inner());
    match sub {
        0 => {
            let raw = a?.as_str()?;
            let p = std::path::PathBuf::from(raw);
            let mut files = Vec::new();
            let mut start_idx = 0usize;
            if p.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&p) {
                    for ent in rd.flatten() {
                        let ep = ent.path();
                        let ext = ep.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                        if ep.is_file() && auto_ui_runtime::ui::photo_service::PHOTO_EXTENSIONS.contains(&ext.as_str()) {
                            files.push(ep);
                        }
                    }
                }
                files.sort();
            } else if p.is_file() {
                let target_name = p.file_name().map(|n| n.to_os_string());
                if let Some(parent) = p.parent() {
                    if let Ok(rd) = std::fs::read_dir(parent) {
                        for ent in rd.flatten() {
                            let ep = ent.path();
                            let ext = ep.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                            if ep.is_file() && auto_ui_runtime::ui::photo_service::PHOTO_EXTENSIONS.contains(&ext.as_str()) {
                                files.push(ep);
                            }
                        }
                    }
                    files.sort();
                    if let Some(tn) = target_name {
                        if let Some(pos) = files.iter().position(|f| f.file_name() == Some(tn.as_os_str())) {
                            start_idx = pos;
                        }
                    }
                }
                if files.is_empty() {
                    files.push(p);
                }
            }
            guard.0 += 1;
            let id = format!("img-sess-{}", guard.0);
            guard.1.insert(id.clone(), ImageSession { files, index: start_idx, requests: 0 });
            Some(V::String(id))
        }
        1 => {
            let sid = a?.as_str()?;
            let s = guard.1.get(sid);
            Some(V::String(serde_json::json!({
                "session": sid,
                "count": s.map(|x| x.files.len()).unwrap_or(0),
                "index": s.map(|x| x.index).unwrap_or(0),
            }).to_string()))
        }
        2 => {
            let sid = a?.as_str()?;
            let uri = guard.1.get(sid)
                .and_then(|s| s.files.get(s.index))
                .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()).to_string_lossy().into_owned())
                .unwrap_or_default();
            Some(V::String(uri))
        }
        3 => {
            let sid = a?.as_str()?;
            let names: Vec<V> = guard.1.get(sid)
                .map(|s| s.files.iter()
                    .map(|p| V::String(p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned()))
                    .collect())
                .unwrap_or_default();
            Some(V::Array(names))
        }
        4 => {
            let sid = a?.as_str()?;
            let delta = integer(b?)?;
            if let Some(s) = guard.1.get_mut(sid) {
                if !s.files.is_empty() {
                    let next = (s.index as i32 + delta).clamp(0, (s.files.len() - 1) as i32) as usize;
                    s.index = next;
                }
                return Some(V::String(format!("ok:{}", s.index)));
            }
            Some(V::String(String::new()))
        }
        5 => {
            let sid = a?.as_str()?;
            let idx = integer(b?)?;
            let _ = c;
            if let Some(s) = guard.1.get_mut(sid) {
                if idx >= 0 && (idx as usize) < s.files.len() {
                    s.index = idx as usize;
                }
                s.requests += 1;
                return Some(V::String(format!("queued:{}", s.index)));
            }
            Some(V::String(String::new()))
        }
        6 => {
            let sid = a?.as_str()?;
            Some(V::Bool(guard.1.remove(sid).is_some()))
        }
        7 => {
            let sid = a?.as_str()?;
            let reqs = guard.1.get(sid).map(|s| s.requests).unwrap_or(0);
            let count = guard.1.get(sid).map(|s| s.files.len()).unwrap_or(0);
            Some(V::String(serde_json::json!({"session": sid, "count": count, "requests": reqs}).to_string()))
        }
        _ => None,
    }
}

fn photo_query_service() -> &'static std::sync::Mutex<auto_ui_runtime::ui::photo_service::PhotoQueryService> {
    static SVC: std::sync::OnceLock<std::sync::Mutex<auto_ui_runtime::ui::photo_service::PhotoQueryService>> =
        std::sync::OnceLock::new();
    SVC.get_or_init(|| {
        let root = auto_ui_runtime::ui::photo_service::resolve_root(None);
        std::sync::Mutex::new(auto_ui_runtime::ui::photo_service::PhotoQueryService::new(root))
    })
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

fn photo_entry_value(root: &std::path::Path, e: &auto_ui_runtime::ui::photo_service::PhotoEntry) -> V {
    let abs = auto_ui_runtime::ui::photo_service::rel_to_path(root, &e.relative_path)
        .to_string_lossy()
        .to_string();
    serde_json::json!({
        "id": e.id,
        "title": auto_ui_runtime::ui::photo_service::display_title(&e.name),
        "name": e.name,
        "rel_dir": e.rel_dir,
        "relative_path": e.relative_path,
        "extension": e.extension,
        "bytes": e.bytes,
        "size_str": auto_ui_runtime::ui::photo_service::human_size(e.bytes),
        "width": e.width,
        "height": e.height,
        "date": auto_ui_runtime::ui::photo_service::date_label(e.mtime),
        "sort_key": e.mtime,
        "thumb_url": abs,
        "full_url": abs,
    })
}

fn photo_scan_op(url: &str) -> Option<V> {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    if path != "/api/photos/scan" {
        return None;
    }
    let mut dir = String::new();
    let mut summary = false;
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == "dir" {
            dir = percent_decode(v);
        } else if k == "entries" && v == "0" {
            summary = true;
        }
    }
    let Some(root) = auto_ui_runtime::ui::photo_service::resolve_root(None) else {
        return Some(serde_json::json!({"entries": [], "dirs": [], "root_missing": true}));
    };
    if !root.exists() {
        return Some(serde_json::json!({"entries": [], "dirs": [], "root_missing": true}));
    }
    let listing = auto_ui_runtime::ui::photo_service::list_directory(&root, &dir).ok()?;
    let entries: Vec<V> = if summary {
        Vec::new()
    } else {
        listing.images.iter().map(|e| photo_entry_value(&root, e)).collect()
    };
    let dirs: Vec<V> = listing.dirs.iter().map(|d| serde_json::json!({
        "name": d.name,
        "rel_path": d.rel_path,
        "image_count": d.image_count,
    })).collect();
    Some(serde_json::json!({
        "dir": listing.dir_rel,
        "entries": entries,
        "dirs": dirs,
        "root_missing": false,
    }))
}

fn photo_window_op(dir: &str, search: &str, sort: &str, start: i32, limit: i32, snapshot: &str) -> Option<V> {
    let root = auto_ui_runtime::ui::photo_service::resolve_root(None);
    let sort = auto_ui_runtime::ui::photo_service::Sort::parse(sort)
        .unwrap_or(auto_ui_runtime::ui::photo_service::Sort::MtimeDesc);
    let req = auto_ui_runtime::ui::photo_service::WindowRequest {
        query: auto_ui_runtime::ui::photo_service::Query {
            dir: dir.to_owned(),
            search: search.to_owned(),
            sort,
        },
        start: start as i64,
        limit: limit as i64,
        snapshot: if snapshot.is_empty() { None } else { Some(snapshot.to_owned()) },
    };
    let mut svc = photo_query_service().lock().unwrap_or_else(|e| e.into_inner());
    let win = svc.window(&req);
    let base = root.as_deref().unwrap_or(std::path::Path::new(""));
    let items: Vec<V> = win.items.iter().map(|e| photo_entry_value(base, e)).collect();
    Some(serde_json::json!({
        "status": win.status.as_str(),
        "start": win.start,
        "items": items,
        "total": win.total,
        "has_more": win.has_more,
        "snapshot": win.snapshot,
    }))
}

fn photo_neighbors_op(dir: &str, search: &str, sort: &str, id: &str) -> Option<V> {
    let sort = auto_ui_runtime::ui::photo_service::Sort::parse(sort)
        .unwrap_or(auto_ui_runtime::ui::photo_service::Sort::MtimeDesc);
    let q = auto_ui_runtime::ui::photo_service::Query {
        dir: dir.to_owned(),
        search: search.to_owned(),
        sort,
    };
    let mut svc = photo_query_service().lock().unwrap_or_else(|e| e.into_inner());
    let nb = svc.neighbors(&q, id);
    Some(serde_json::json!({
        "status": nb.status.as_str(),
        "prev": nb.prev.unwrap_or_default(),
        "next": nb.next.unwrap_or_default(),
        "position": nb.position.unwrap_or(0),
        "total": nb.total,
        "snapshot": nb.snapshot,
    }))
}

fn file_session() -> &'static auto_host_runtime::file_session::FileSession {
    use auto_host_runtime::file_session::{FileSession, FileWritePermissions};
    static SESSION: std::sync::OnceLock<FileSession> = std::sync::OnceLock::new();
    SESSION.get_or_init(|| {
        let session = FileSession::default();
        let root = std::env::var("AUTO_FS_ROOT")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| std::env::var("HOME").ok().filter(|s| !s.trim().is_empty()))
            .or_else(|| std::env::var("USERPROFILE").ok().filter(|s| !s.trim().is_empty()));
        if let Some(dir) = root {
            let perms = FileWritePermissions {
                create: true,
                rename: true,
                copy: true,
                delete: true,
            };
            let _ = session.grant(std::path::Path::new(&dir), perms);
        }
        session
    })
}

fn copy_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        std::fs::copy(src, dst)?;
    }
    Ok(())
}

fn build_fs_tree(root: &std::path::Path, dir: &std::path::Path, depth: i32) -> Vec<V> {
    if depth <= 0 {
        return Vec::new();
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for ent in rd.flatten() {
        let p = ent.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned();
        if name.is_empty() || name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        if p.is_dir() {
            dirs.push((name, rel, p));
        } else if p.is_file() {
            files.push((name, rel));
        }
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (name, rel, p) in dirs {
        let children = build_fs_tree(root, &p, depth - 1);
        out.push(json!({
            "id": rel, "label": name, "children": children,
            "kind": "dir", "icon": "folder", "is_leaf": false, "badge": ""
        }));
    }
    for (name, rel) in files {
        out.push(json!({
            "id": rel, "label": name, "children": [],
            "kind": "file", "icon": "file-text", "is_leaf": true, "badge": ""
        }));
    }
    out
}

fn console_buf() -> &'static std::sync::Mutex<Vec<String>> {
    static BUF: std::sync::OnceLock<std::sync::Mutex<Vec<String>>> = std::sync::OnceLock::new();
    BUF.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

fn console_op(sub: i32, a: Option<&V>) -> Option<V> {
    let mut buf = console_buf().lock().unwrap_or_else(|e| e.into_inner());
    match sub {
        0 => {
            buf.push(text(a?));
            Some(V::Null)
        }
        1 => Some(V::String(buf.join("\n"))),
        2 => {
            buf.clear();
            Some(V::Null)
        }
        _ => None,
    }
}

fn code_editor_op(sub: i32, args: &[Option<&V>]) -> Option<V> {
    use auto_ui_runtime::ui::code_editor::{
        code_editor_ape_action, code_editor_ape_decorations, code_editor_ape_diff,
        code_editor_ape_diff_catalog, code_editor_ape_doc_event, code_editor_ape_folding,
        code_editor_ape_lsp_format, code_editor_ape_lsp_navigate, code_editor_ape_lsp_symbols,
        code_editor_ape_outline, code_editor_ape_state, code_editor_ape_syntax_viewport,
        code_editor_ape_tab_close, code_editor_ape_tab_event, code_editor_ape_tab_open,
        code_editor_ape_tab_view, code_editor_ape_task_cancel, code_editor_ape_task_catalog,
        code_editor_ape_task_poll, code_editor_ape_task_run, code_editor_clipboard_op,
        code_editor_cursor, code_editor_delta, code_editor_edit, code_editor_load_file,
        code_editor_redo, code_editor_select_all, code_editor_set_cursor, code_editor_set_text,
        code_editor_text, code_editor_undo, code_editor_with, m5_ops, search_ops, ClipboardOp,
    };
    let s = |i: usize| -> Option<&str> { args.get(i).and_then(|v| *v)?.as_str() };
    let n = |i: usize| -> Option<i32> { integer(args.get(i).and_then(|v| *v)?) };
    let b = |i: usize| -> Option<bool> { args.get(i).and_then(|v| *v)?.as_bool() };
    match sub {
        0 => Some(V::String(code_editor_text(s(0)?).unwrap_or_default())),
        1 => Some(V::Bool(code_editor_set_text(s(0)?, s(1)?))),
        2 => Some(V::from(code_editor_cursor(s(0)?).map(|c| c.0 as i32).unwrap_or(0))),
        3 => Some(V::from(code_editor_cursor(s(0)?).map(|c| c.1 as i32).unwrap_or(0))),
        4 => Some(V::from(code_editor_cursor(s(0)?).map(|c| c.2 as i32).unwrap_or(0))),
        5 => Some(V::Bool(code_editor_undo(s(0)?))),
        6 => Some(V::Bool(code_editor_redo(s(0)?))),
        7 => Some(V::Bool(code_editor_clipboard_op(s(0)?, ClipboardOp::Cut))),
        8 => Some(V::Bool(code_editor_clipboard_op(s(0)?, ClipboardOp::Copy))),
        9 => Some(V::Bool(code_editor_clipboard_op(s(0)?, ClipboardOp::Paste))),
        10 => Some(V::Bool(code_editor_select_all(s(0)?))),
        11 => {
            let line = n(1)?.max(0) as usize;
            Some(V::Bool(code_editor_with(s(0)?, |c| c.fold_toggle(line)).unwrap_or(false)))
        }
        12 => Some(V::from(code_editor_with(s(0)?, |c| c.fold_hidden_count() as i32).unwrap_or(0))),
        13 => Some(V::String(code_editor_delta(s(0)?).unwrap_or_default())),
        14 => Some(V::from(code_editor_load_file(s(0)?, s(1)?).unwrap_or(-1))),
        15 => Some(V::Bool(code_editor_set_cursor(s(0)?, n(1)?.max(0) as usize, n(2)?.max(0) as usize))),
        16 => Some(V::Bool(code_editor_edit(s(0)?, n(1)?.max(0) as usize, n(2)?.max(0) as usize, s(3)?))),
        17 => Some(V::String(search_ops::execute(s(0)?, s(1)?))),
        18 => Some(V::Bool(m5_ops::document_open(s(0)?, s(1)?))),
        19 => Some(V::Bool(m5_ops::document_close(s(0)?))),
        20 => Some(V::String(m5_ops::document_load(s(0)?, s(1)?))),
        21 => Some(V::String(m5_ops::document_save(s(0)?, s(1)?))),
        22 => Some(V::String(m5_ops::document_state(s(0)?))),
        23 => Some(V::String(m5_ops::disk_stamp(s(0)?))),
        24 => Some(V::String(m5_ops::apply_edits(s(0)?, s(1)?))),
        25 => Some(V::String(m5_ops::draft(s(0)?, s(1)?))),
        26 => Some(V::String(code_editor_ape_outline(s(0)?).unwrap_or_default())),
        27 => Some(V::String(code_editor_ape_state())),
        28 => Some(V::String(code_editor_ape_action(s(0)?))),
        29 => Some(V::String(code_editor_ape_diff_catalog())),
        30 => Some(V::String(code_editor_ape_diff(s(0)?, s(1)?, n(2)?.max(0) as usize, s(3)?, s(4)?, b(5)?))),
        31 => Some(V::String(code_editor_ape_tab_open(s(0)?, s(1)?, s(2)?))),
        32 => Some(V::String(code_editor_ape_tab_event(s(0)?, s(1)?, s(2)?))),
        33 => Some(V::String(code_editor_ape_tab_close(s(0)?))),
        34 => Some(V::String(code_editor_ape_tab_view(s(0)?))),
        35 => Some(V::String(code_editor_ape_task_catalog())),
        36 => Some(V::String(code_editor_ape_task_run(s(0)?, s(1)?, s(2)?, s(3)?))),
        37 => Some(V::String(code_editor_ape_task_poll(s(0)?, n(1)?.max(0) as u64))),
        38 => Some(V::String(code_editor_ape_task_cancel(s(0)?))),
        39 => Some(V::String(code_editor_ape_syntax_viewport(s(0)?, n(1)?.max(0) as usize, n(2)?.max(0) as usize, s(3)?))),
        40 => Some(V::String(code_editor_ape_folding(s(0)?, n(1)?.max(0) as usize, n(2)?.max(0) as usize))),
        41 => Some(V::String(code_editor_ape_decorations(s(0)?, n(1)?.max(0) as usize, n(2)?.max(0) as usize))),
        42 => Some(V::String(code_editor_ape_lsp_symbols(s(0)?, s(1)?))),
        43 => Some(V::String(code_editor_ape_lsp_navigate(s(0)?, s(1)?, s(2)?, n(3)?.max(0) as usize, n(4)?.max(0) as usize))),
        44 => Some(V::String(code_editor_ape_lsp_format(s(0)?, s(1)?, n(2)?.max(0) as u32, b(3)?))),
        45 => Some(V::String(code_editor_ape_doc_event(s(0)?, s(1)?, s(2)?))),
        46 => Some(__native_editor_ops::parse_json(s(0)?)),
        47 => Some(V::Bool(__native_editor_ops::focus(s(0)?))),
        48 => Some(V::String(__native_editor_ops::get_selection(s(0)?))),
        49 => Some(V::String(__native_editor_ops::view_snapshot(s(0)?))),
        50 => Some(V::String(__native_editor_ops::view_restore(s(0)?, s(1)?, i64::from(n(2)?)))),
        51 => Some(V::Bool(__native_editor_ops::reveal_range(s(0)?, i64::from(n(1)?), i64::from(n(2)?), b(3)?))),
        52 => Some(V::Bool(__native_editor_ops::set_find_highlights(s(0)?, s(1)?, i64::from(n(2)?)))),
        53 => Some(V::Bool(__native_editor_ops::replace_batch(s(0)?, s(1)?))),
        54 => Some(V::Bool(__native_editor_ops::replace_range(s(0)?, i64::from(n(1)?), i64::from(n(2)?), s(3)?))),
        55 => Some(V::String(__native_editor_ops::extract_outline(s(0)?, s(1)?, i64::from(n(2)?)))),
        56 => Some(V::String(__native_editor_ops::resolve_anchor(s(0)?, s(1)?, i64::from(n(2)?), s(3)?))),
        57 => Some(V::Bool(__native_editor_ops::schedule_anchor_reveal(
            i64::from(n(0)?), s(1)?, s(2)?, i64::from(n(3)?), s(4)?, s(5)?,
            i64::from(n(6)?), i64::from(n(7)?), i64::from(n(8)?), i64::from(n(9)?), s(10)?,
        ))),
        58 => Some(V::Bool(__native_editor_ops::cancel_anchor_reveal())),
        59 => Some(V::Bool(__native_editor_ops::read_mode_copy())),
        60 => Some(V::Bool(__native_editor_ops::read_mode_select_all())),
        _ => None,
    }
}

fn walk_dir_flat(dir: &std::path::Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return; };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        if p.is_dir() {
            walk_dir_flat(&p, out);
        } else {
            out.push(p.to_string_lossy().into_owned());
        }
    }
}

fn env_overlay() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    static MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn env_get_value(key: &str) -> String {
    if let Some(v) = env_overlay().lock().unwrap_or_else(|e| e.into_inner()).get(key) {
        return v.clone();
    }
    std::env::var(key).unwrap_or_default()
}

fn local_clock_json_value() -> String {
    let native = auto_host_runtime::native_std::time::local_clock_json();
    if !native.is_empty() {
        return native;
    }
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let epoch_ms = dur.as_millis() as i64;
    let secs = dur.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let hour = tod / 3600;
    let min = (tod % 3600) / 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    json!({
        "date": format!("{:04}-{:02}-{:02}", y, m, d),
        "time": format!("{:02}:{:02}", hour, min),
        "epoch": epoch_ms.to_string(),
        "off": 0,
    }).to_string()
}

fn http_status_cell() -> &'static std::sync::atomic::AtomicI32 {
    static ST: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
    &ST
}

fn transfer_registry() -> &'static std::sync::Mutex<std::collections::HashMap<u64, auto_native_std::http::transfer::FileTransfer>> {
    static REG: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u64, auto_native_std::http::transfer::FileTransfer>>> = std::sync::OnceLock::new();
    REG.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn sqlite_registry() -> &'static std::sync::Mutex<(u64, std::collections::HashMap<u64, auto_native_std::sqlite::SqliteDb>)> {
    static REG: std::sync::OnceLock<std::sync::Mutex<(u64, std::collections::HashMap<u64, auto_native_std::sqlite::SqliteDb>)>> = std::sync::OnceLock::new();
    REG.get_or_init(|| std::sync::Mutex::new((1, std::collections::HashMap::new())))
}

fn sqlite_op(sub: i32, a: Option<&V>, b: Option<&V>) -> Option<V> {
    match sub {
        0 => {
            let path = a?.as_str()?;
            let db = auto_native_std::sqlite::open(path);
            let mut guard = sqlite_registry().lock().unwrap_or_else(|e| e.into_inner());
            let id = guard.0;
            guard.0 = guard.0.wrapping_add(1).max(1);
            guard.1.insert(id, db);
            Some(json!({"__sqlite_id": id}))
        }
        1 => Some(V::String(auto_native_std::sqlite::last_error())),
        2 => {
            let id = a?.get("__sqlite_id").and_then(|v| v.as_u64()).unwrap_or(0);
            let sql = b?.as_str()?;
            let db = sqlite_registry().lock().unwrap_or_else(|e| e.into_inner()).1.get(&id).cloned();
            let n = db.map(|d| d.exec(sql)).unwrap_or(-1);
            Some(V::from(n))
        }
        3 => {
            let id = a?.get("__sqlite_id").and_then(|v| v.as_u64()).unwrap_or(0);
            let sql = b?.as_str()?;
            let db = sqlite_registry().lock().unwrap_or_else(|e| e.into_inner()).1.get(&id).cloned();
            let rows = db.map(|d| d.query(sql)).unwrap_or_default();
            Some(V::Array(rows.into_iter().map(|r| V::Array(r.into_iter().map(V::String).collect())).collect()))
        }
        4 => {
            let id = a?.get("__sqlite_id").and_then(|v| v.as_u64()).unwrap_or(0);
            let db = sqlite_registry().lock().unwrap_or_else(|e| e.into_inner()).1.get(&id).cloned();
            Some(V::from(db.map(|d| d.last_insert_rowid()).unwrap_or(0)))
        }
        5 => {
            auto_native_std::sqlite::clear_error();
            Some(V::Null)
        }
        _ => None,
    }
}

fn term_registry() -> &'static std::sync::Mutex<(i32, std::collections::HashMap<i32, Vec<String>>)> {
    static REG: std::sync::OnceLock<std::sync::Mutex<(i32, std::collections::HashMap<i32, Vec<String>>)>> = std::sync::OnceLock::new();
    REG.get_or_init(|| std::sync::Mutex::new((1, std::collections::HashMap::new())))
}

fn term_op(sub: i32, a: Option<&V>, b: Option<&V>, _c: Option<&V>) -> Option<V> {
    let mut guard = term_registry().lock().unwrap_or_else(|e| e.into_inner());
    match sub {
        0 => {
            let id = guard.0;
            guard.0 = guard.0.wrapping_add(1).max(1);
            guard.1.insert(id, Vec::new());
            Some(V::from(id))
        }
        1 => Some(V::Bool(guard.1.remove(&integer(a?)?).is_some())),
        2 => {
            let id = integer(a?)?;
            let line = b?.as_str()?.to_owned();
            if let Some(rows) = guard.1.get_mut(&id) {
                rows.push(line);
                Some(V::Bool(true))
            } else {
                Some(V::Bool(false))
            }
        }
        3 => Some(V::from(if guard.1.contains_key(&integer(a?)?) { 0 } else { -1 })),
        4 => Some(V::Bool(guard.1.contains_key(&integer(a?)?))),
        5 => {
            let rows = guard.1.get(&integer(a?)?).cloned().unwrap_or_default();
            Some(V::Array(rows.into_iter().map(V::String).collect()))
        }
        6 => Some(V::Bool(!guard.1.contains_key(&integer(a?)?))),
        7 => {
            let id = guard.0;
            guard.0 = guard.0.wrapping_add(1).max(1);
            guard.1.insert(id, Vec::new());
            Some(V::from(id))
        }
        8 | 9 | 12 | 13 | 14 | 16 | 17 | 27 | 28 | 29 => Some(V::from(0)),
        10 => Some(V::from(100)),
        11 => Some(V::from(30)),
        15 => Some(V::Bool(false)),
        18 | 22 | 24 | 26 => Some(V::String(String::new())),
        19 => Some(V::from(802)),
        20 => Some(V::from(482)),
        21 | 23 | 25 => Some(V::Array(Vec::new())),
        _ => None,
    }
}

fn http_op(sub: i32, a: Option<&V>, b: Option<&V>, c: Option<&V>) -> Option<V> {
    use std::sync::atomic::Ordering;
    match sub {
        0 => {
            let url = a?.as_str()?;
            let (status, body) = auto_host_runtime::native_std::http::post_bearer_sync(url, "", "");
            http_status_cell().store(status, Ordering::Relaxed);
            Some(json!({"status": status, "body": body}))
        }
        1 => Some(V::from(http_status_cell().load(Ordering::Relaxed))),
        2 => {
            let url = a?.as_str()?;
            let req_body = b?.as_str()?;
            let token = c?.as_str()?;
            let (status, body) = auto_host_runtime::native_std::http::post_bearer_sync(url, req_body, token);
            http_status_cell().store(status, Ordering::Relaxed);
            Some(V::String(body))
        }
        3 => Some(V::String(a?.get("body").and_then(|v| v.as_str()).unwrap_or("").to_owned())),
        4 => {
            let url = a?.as_str()?;
            let req_body = b?.as_str()?;
            Some(V::String(auto_host_runtime::native_std::http::post_json(url, req_body)))
        }
        5 => {
            let url = a?.as_str()?;
            let dest = b?.as_str()?;
            let opts = c?.as_str()?;
            let tr = auto_native_std::http::transfer::transfer_download(url, dest, opts);
            let id = tr.id();
            transfer_registry().lock().unwrap_or_else(|e| e.into_inner()).insert(id, tr);
            Some(json!({"__transfer_id": id}))
        }
        6 => {
            let id = a?.get("__transfer_id").and_then(|v| v.as_u64()).unwrap_or(0);
            let done = transfer_registry().lock().unwrap_or_else(|e| e.into_inner())
                .get(&id).map(|tr| tr.is_terminal()).unwrap_or(true);
            Some(V::Bool(done))
        }
        7 => Some(V::from(a?.get("status").and_then(integer).unwrap_or(0))),
        8 => {
            let url = a?.as_str()?;
            let req_body = b?.as_str()?;
            let r = auto_native_std::http::post_json_reply(url, req_body);
            let status = r.status() as i32;
            http_status_cell().store(status, Ordering::Relaxed);
            Some(json!({"status": status, "body": r.body()}))
        }
        9 => {
            let url = a?.as_str()?;
            let req_body = b?.as_str()?;
            let r = auto_native_std::http::put(url, req_body);
            let status = r.status() as i32;
            http_status_cell().store(status, Ordering::Relaxed);
            Some(json!({"status": status, "body": r.body()}))
        }
        10 => {
            let url = a?.as_str()?;
            let r = auto_native_std::http::delete(url);
            let status = r.status() as i32;
            http_status_cell().store(status, Ordering::Relaxed);
            Some(json!({"status": status, "body": r.body()}))
        }
        11 => {
            let url = a?.as_str()?;
            let req_body = b?.as_str()?;
            let r = auto_native_std::http::post(url, req_body);
            let status = r.status() as i32;
            http_status_cell().store(status, Ordering::Relaxed);
            Some(json!({"status": status, "body": r.body()}))
        }
        12 => Some(json!({"state": "failed", "error": "desktop local mode"})),
        13 => Some(V::String(a.map(|v| v.to_string()).unwrap_or_else(|| "{}".to_owned()))),
        14 => Some(json!({"ok": false, "status": 501, "error": "desktop local mode"})),
        15 | 16 => Some(json!({
            "ok": false,
            "status": b.and_then(integer).unwrap_or(400),
            "error": c.and_then(|v| v.as_str()).unwrap_or("upload_error"),
        })),
        17 => Some(V::String(a.and_then(|v| v.as_str()).unwrap_or("").to_owned())),
        _ => None,
    }
}

fn diff_op(sub: i32, args: &[Option<&V>]) -> Option<V> {
    use auto_ui_runtime::ui::code_editor::diff::envelope::{
        diff_dirs_envelope, diff_files_envelope_from_paths,
        diff_files_envelope_from_paths_window, diff_snapshots_envelope,
    };
    let s = |i: usize| -> Option<&str> { args.get(i).and_then(|v| *v)?.as_str() };
    let n = |i: usize| -> Option<usize> { Some(integer(args.get(i).and_then(|v| *v)?)?.max(0) as usize) };
    Some(V::String(match sub {
        0 => diff_files_envelope_from_paths(s(0)?, s(1)?, n(2)?),
        1 => diff_files_envelope_from_paths_window(s(0)?, s(1)?, n(2)?, n(3)?, n(4)?),
        2 => diff_dirs_envelope(s(0)?, s(1)?),
        3 => diff_snapshots_envelope(s(0)?, s(1)?),
        _ => return None,
    }))
}

fn fs_op(sub: i32, a: Option<&V>, b: Option<&V>, c: Option<&V>, d: Option<&V>) -> Option<V> {
    use std::path::Path;
    Some(match sub {
        0 => {
            let base = Path::new(a?.as_str()?);
            V::String(base.join(b?.as_str()?).to_string_lossy().into_owned())
        }
        1 => {
            let secs = std::fs::metadata(a?.as_str()?)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            V::from(secs)
        }
        2 => {
            let mut names = Vec::new();
            if let Ok(rd) = std::fs::read_dir(a?.as_str()?) {
                for entry in rd.flatten() {
                    names.push(V::String(entry.file_name().to_string_lossy().into_owned()));
                }
            }
            V::Array(names)
        }
        3 => {
            let mut names = Vec::new();
            if let Ok(rd) = std::fs::read_dir(a?.as_str()?) {
                for entry in rd.flatten() {
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
            V::String(serde_json::to_string(&names).unwrap_or_else(|_| "[]".into()))
        }
        4 => {
            std::fs::rename(a?.as_str()?, b?.as_str()?).ok()?;
            V::Null
        }
        5 => {
            copy_recursive(Path::new(a?.as_str()?), Path::new(b?.as_str()?)).ok()?;
            V::Null
        }
        6 => {
            let p = std::fs::canonicalize(a?.as_str()?).ok().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            V::String(p)
        }
        7 => V::String(file_session().read_root().unwrap_or_default()),
        8 => {
            let path = a?.as_str()?;
            let res = if path.is_empty() {
                file_session().list_root()
            } else {
                file_session().list(Path::new(path))
            };
            match res {
                Ok(listing) => V::String(json!({
                    "ok": true, "path": listing.path, "entries": listing.entries
                }).to_string()),
                Err(_) => V::String(String::new()),
            }
        }
        9 => {
            let op = a?.as_str()?;
            let path = b?.as_str()?;
            let target = c?.as_str()?;
            let ok = auto_host_runtime::file_session::FileMutation::from_request(op, path, target)
                .is_some_and(|m| file_session().mutate(m).is_ok());
            V::Bool(ok)
        }
        10 => V::Bool(Path::new(a?.as_str()?).is_dir()),
        11 => V::from(std::fs::metadata(a?.as_str()?).map(|m| m.len() as i64).unwrap_or(-1)),
        12 => V::Bool(Path::new(a?.as_str()?).exists()),
        13 => V::from(auto_native_std::fs::create_dir(a?.as_str()?)),
        14 => V::from(if std::fs::write(a?.as_str()?, b?.as_str()?).is_ok() { 0 } else { -1 }),
        15 => V::Bool(auto_native_std::fs::remove_dir(a?.as_str()?)),
        16 => V::from(auto_native_std::fs::delete(a?.as_str()?)),
        17 => {
            let ext = Path::new(a?.as_str()?).extension().and_then(|e| e.to_str()).unwrap_or("").to_owned();
            V::String(ext)
        }
        18 => V::String(a?.as_str()?.to_owned()),
        19 => {
            let dir = Path::new(a?.as_str()?);
            let depth = integer(b?)?;
            let nodes = build_fs_tree(dir, dir, depth);
            V::String(V::Array(nodes).to_string())
        }
        20 => V::String(std::fs::read_to_string(a?.as_str()?).unwrap_or_default()),
        21 => {
            let sz = std::fs::metadata(a?.as_str()?).map(|m| m.len() as i64).unwrap_or(-1);
            V::from(sz)
        }
        22 => {
            let mut out = Vec::new();
            walk_dir_flat(Path::new(a?.as_str()?), &mut out);
            V::String(serde_json::to_string(&out).unwrap_or_else(|_| "[]".into()))
        }
        23 => {
            let off = integer(b?)?.max(0) as usize;
            let lim = integer(c?)?.max(0) as usize;
            V::String(auto_host_runtime::native_std::fs::read_text_range(a?.as_str()?, off, lim))
        }
        24 => V::Array(auto_host_runtime::native_std::fs::read_bytes_list(a?.as_str()?)),
        25 => V::from(auto_host_runtime::native_std::fs::write_bytes_json(a?.as_str()?, b?)),
        26 => { let _ = std::fs::create_dir_all(a?.as_str()?); V::Null }
        27 => V::Bool(auto_native_std::fs::remove_dir_all(a?.as_str()?)),
        28 => V::String(auto_host_runtime::native_std::fs::versioned_read(a?.as_str()?)),
        29 => V::String(auto_host_runtime::native_std::fs::versioned_write(
            a?.as_str()?, b?.as_str()?, c?.as_str()?, d?.as_str()?,
        )),
        30 => V::String(auto_native_std::fs::read_file_b64(a?.as_str()?)),
        31 => V::String(auto_native_std::fs::b64_inspect(a?.as_str()?)),
        32 => V::String(auto_native_std::fs::file_identity(a?.as_str()?)),
        33 => V::String(auto_native_std::hash::file_sha256(a?.as_str()?)),
        34 => V::String(auto_native_std::fs::write_b64_exclusive(a?.as_str()?, b?.as_str()?)),
        35 => V::from(auto_native_std::fs::copy(a?.as_str()?, b?.as_str()?)),
        36 => {
            let p = Path::new(a?.as_str()?);
            let par = p.parent().map(|q| q.to_string_lossy().into_owned()).unwrap_or_default();
            V::String(par)
        }
        37 => {
            let p = Path::new(a?.as_str()?);
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned();
            V::String(name)
        }
        38 => V::from(if Path::new(a?.as_str()?).exists() { 0 } else { -1 }),
        39 => {
            let mut out = Vec::new();
            walk_dir_flat(Path::new(a?.as_str()?), &mut out);
            V::Array(out.into_iter().map(V::String).collect())
        }
        _ => return None,
    })
}

impl Arena {
    fn put(&mut self, v: V) -> i32 {
        self.items.push(v);
        (self.items.len() - 1) as i32
    }

    fn get(&self, h: i32) -> Option<&V> {
        self.items.get(h as usize)
    }

    fn apply(&mut self, op: i32, x: i32, y: i32, z: i32) -> Option<i32> {
        let value = match op {
            1 => serde_json::from_str(LITERALS.get(x as usize)?).ok()?,
            2 => return self.slots.get(x as usize).copied(),
            3 => {
                let mut h = y;
                let incoming = self.get(y)?;
                let old_h = *self.slots.get(x as usize)?;
                if incoming.is_null() && self.get(old_h).is_some_and(|v| v.is_array()) {
                    h = self.put(V::Array(vec![]));
                }
                *self.slots.get_mut(x as usize)? = h;
                return Some(h);
            }
            4 => {
                let obj = self.get(x)?;
                let key = self.get(y)?;
                if obj.is_null() && key.is_string() && self.checkpoints.is_empty() {
                    V::Null
                } else {
                    lookup(obj, key)?.clone()
                }
            }
            5 => V::from(size(self.get(x)?)?),
            6 => V::Array(vec![]),
            7 => {
                let item = self.get(y)?.clone();
                self.items.get_mut(x as usize)?.as_array_mut()?.push(item);
                return Some(x);
            }
            8 => V::Object(Default::default()),
            9 => {
                let key = self.get(y)?.clone();
                let item = self.get(z)?.clone();
                let obj = self.items.get_mut(x as usize)?;
                match key {
                    V::String(k) => { obj.as_object_mut()?.insert(k, item); }
                    V::Number(n) => *obj.get_mut(n.as_u64()? as usize)? = item,
                    _ => return None,
                }
                return Some(x);
            }
            10 => return Some(self.get(x)?.as_bool()? as i32),
            11 => V::from(x),
            12 => return size(self.get(x)?),
            13 => V::Bool(!self.get(x)?.as_bool()?),
            14 => {
                let value = self.get(x)?;
                if let Some(n) = integer(value) {
                    V::from(n.checked_neg()?)
                } else {
                    let f = -number(value)?;
                    if !f.is_finite() { return None; }
                    V::from(f)
                }
            }
            15 => V::String(self.get(x)?.as_str()?.to_lowercase()),
            16 => V::Bool(self.get(x)?.as_str()?.contains(self.get(y)?.as_str()?)),
            17 => if self.checkpoints.is_empty() {
                serde_json::from_str(self.get(x)?.as_str()?).unwrap_or(V::Null)
            } else {
                serde_json::from_str(self.get(x)?.as_str()?).ok()?
            },
            18 => V::String(self.get(x)?.to_string()),
            19 => V::from(TRACK),
            20..=32 => binary(op, self.get(x)?, self.get(y)?)?,
            33 => self.get(x)?.clone(),
            34 => {
                let start = usize::try_from(integer(self.get(y)?)?).ok()?;
                let len = usize::try_from(integer(self.get(z)?)?).ok()?;
                V::String(self.get(x)?.as_str()?.chars().skip(start).take(len).collect())
            }
            35 => {
                use std::hash::{BuildHasher, Hasher};
                let id = || std::collections::hash_map::RandomState::new().build_hasher().finish();
                let (a,b) = (id(),id());
                V::String(format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
                                  a>>32, (a>>16)&0xffff, a&0xfff,
                                  ((b>>48)&0x3fff)|0x8000, b&0xffffffffffff))
            }
            36 => return Some(serde_json::from_str::<V>(self.get(x)?.as_str()?).is_ok() as i32),
            37 => return Some(0),
            38 => {
                self.focus = Some(self.get(x)?.as_str()?.to_owned());
                return Some(0);
            }
            39 => V::String(text(self.get(x)?)),
            40 => {
                self.checkpoints.push((self.items.clone(), self.slots.clone(),
                                       self.navigate.clone(), self.focus.clone(), self.writes.len()));
                return Some(0);
            }
            42 => V::String(self.get(x)?.as_str()?.trim().to_owned()),
            43 => {
                let value = self.get(x)?;
                if let Some(s) = value.as_str() {
                    match s.trim().parse::<i32>() {
                        Ok(n) => V::from(n),
                        Err(_) if self.checkpoints.is_empty() => V::from(0),
                        Err(_) => return None,
                    }
                } else if let Some(n) = integer(value) {
                    V::from(n)
                } else {
                    let n = value.as_f64()?.trunc();
                    if n < i32::MIN as f64 || n > i32::MAX as f64 { return None; }
                    V::from(n as i32)
                }
            }
            44 => {
                let path = self.get(x)?.as_str()?;
                if !path.starts_with('/') || path.starts_with("//") { return None; }
                self.navigate = Some(path.to_owned());
                return Some(0);
            }
            45 => {
                let raw = self.route_param(self.get(x)?.as_str()?)?;
                if y == 1 {
                    V::String(raw)
                } else if let Ok(n) = raw.parse::<i32>() {
                    V::from(n)
                } else {
                    V::String(raw)
                }
            }
            46 => {
                let key = self.get(x)?.as_str()?;
                let value = self.writes.iter().rev().find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone()).unwrap_or_else(|| storage_get(key));
                V::String(value)
            }
            47 => {
                let key = self.get(x)?.as_str()?.to_owned();
                let value = self.get(y)?.as_str()?.to_owned();
                self.writes.push((key, value));
                return Some(0);
            }
            48 => return Some(self.get(x)?.is_null() as i32),
            49 => {
                let f = number(self.get(x)?)?.floor();
                if !f.is_finite() { return None; }
                if f >= i64::MIN as f64 && f <= i64::MAX as f64 {
                    V::from(f as i64)
                } else {
                    V::from(f)
                }
            }
            50 => {
                *self.more.get_mut(x as usize)? = y;
                return Some(0);
            }
            51 => return Some(0),
            52 => {
                let f = self.get(x)?.as_str()?.parse::<f64>().ok()?;
                if !f.is_finite() { return None; }
                V::from(f)
            }
            53 => return integer(self.get(x)?),
            54 => scan_local_media(),
            55 => {
                let s = self.get(x)?.as_str()?;
                let sep = self.get(y)?.as_str()?;
                V::Array(s.split(sep).map(|p| V::String(p.to_owned())).collect())
            }
            56 => {
                let s = self.get(x)?.as_str()?;
                let needle = self.get(y)?.as_str()?;
                let idx = s.find(needle).map(|b| s[..b].chars().count() as i32).unwrap_or(-1);
                V::from(idx)
            }
            57 => {
                let s = self.get(x)?.as_str()?;
                let needle = self.get(y)?.as_str()?;
                let start = usize::try_from(integer(self.get(z)?)?).ok()?;
                let byte_start = s.char_indices().nth(start).map(|(b, _)| b).unwrap_or(s.len());
                let idx = s[byte_start..].find(needle)
                    .map(|rel| (start + s[byte_start..byte_start + rel].chars().count()) as i32)
                    .unwrap_or(-1);
                V::from(idx)
            }
            58 => {
                let s = self.get(x)?.as_str()?;
                let start = usize::try_from(integer(self.get(y)?)?).ok()?;
                let end = usize::try_from(integer(self.get(z)?)?).ok()?;
                let out: String = if end >= start {
                    s.chars().skip(start).take(end - start).collect()
                } else {
                    String::new()
                };
                V::String(out)
            }
            59 => {
                let f = number(self.get(x)?)?.cos();
                if !f.is_finite() { return None; }
                V::from(f)
            }
            60 => {
                let f = number(self.get(x)?)?.sin();
                if !f.is_finite() { return None; }
                V::from(f)
            }
            61 => {
                let f = number(self.get(x)?)?.atan2(number(self.get(y)?)?);
                if !f.is_finite() { return None; }
                V::from(f)
            }
            62 => {
                let s = self.get(x)?.as_str()?;
                let from = self.get(y)?.as_str()?;
                let to = self.get(z)?.as_str()?;
                V::String(s.replace(from, to))
            }
            63 => {
                let f = number(self.get(x)?)?;
                if !f.is_finite() { return None; }
                V::from(f)
            }
            64 => {
                let arg = if y != 0 { self.get(y) } else { None };
                sys_op(x, arg)?
            }
            65 => {
                let idx = usize::try_from(integer(self.get(y)?)?).ok()?;
                let arr = self.items.get_mut(x as usize)?.as_array_mut()?;
                if idx >= arr.len() { return None; }
                arr.remove(idx)
            }
            66 => V::Bool(self.get(x)?.as_str()?.starts_with(self.get(y)?.as_str()?)),
            67 => V::Bool(self.get(x)?.as_str()?.ends_with(self.get(y)?.as_str()?)),
            68 => {
                let s = self.get(x)?.as_str()?;
                let start = usize::try_from(integer(self.get(y)?)?).ok()?;
                V::String(s.chars().skip(start).collect())
            }
            69 => {
                let code = integer(self.get(x)?).unwrap_or(0);
                std::process::exit(code);
            }
            70 => {
                let arr = self.items.get_mut(x as usize)?.as_array_mut()?;
                arr.pop().unwrap_or(V::Null)
            }
            71 => {
                let key = self.get(y)?.as_str()?;
                let has = match self.get(x)? {
                    V::Object(m) => m.contains_key(key),
                    V::String(s) => serde_json::from_str::<V>(s)
                        .ok()
                        .and_then(|v| v.as_object().map(|m| m.contains_key(key)))
                        .unwrap_or(false),
                    _ => false,
                };
                V::Bool(has)
            }
            72 => {
                let raw = self.get(x)?.as_str()?;
                let key = self.get(y)?.as_str()?;
                let fallback = self.get(z)?.as_str()?.to_owned();
                let out = serde_json::from_str::<V>(raw)
                    .ok()
                    .and_then(|v| v.as_object()?.get(key)?.as_str().map(|s| s.to_owned()))
                    .unwrap_or(fallback);
                V::String(out)
            }
            73 => {
                let raw = self.get(x)?.as_str()?;
                let key = self.get(y)?.as_str()?;
                let fallback = integer(self.get(z)?)?;
                let out = serde_json::from_str::<V>(raw)
                    .ok()
                    .and_then(|v| v.as_object()?.get(key).and_then(integer))
                    .unwrap_or(fallback);
                V::from(out)
            }
            74 => {
                let ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                V::from(ms)
            }
            75 => {
                use std::hash::{BuildHasher, Hasher};
                let h = std::collections::hash_map::RandomState::new().build_hasher().finish();
                V::from((h as f64) / (u64::MAX as f64))
            }
            76 => {
                let key = self.get(x)?.as_str()?;
                V::String(env_get_value(key))
            }
            77 => {
                let a = if y != 0 { self.get(y) } else { None };
                let b = if z != 0 { self.get(z) } else { None };
                let c = if self.more[0] != 0 { self.get(self.more[0]) } else { None };
                let d = if self.more[1] != 0 { self.get(self.more[1]) } else { None };
                fs_op(x, a, b, c, d)?
            }
            78 => {
                let s = self.get(x)?.as_str()?;
                let idx = usize::try_from(integer(self.get(y)?)?).ok()?;
                V::from(s.chars().nth(idx).map(|c| c as i32).unwrap_or(0))
            }
            79 => {
                let s = self.get(x)?.as_str()?;
                let idx = usize::try_from(integer(self.get(y)?)?).ok()?;
                V::String(s.chars().nth(idx).map(|c| c.to_string()).unwrap_or_default())
            }
            80 => {
                let v = self.get(x)?;
                if let Some(n) = integer(v) {
                    V::from(n)
                } else {
                    let s = v.as_str()?;
                    V::from(s.chars().next().map(|c| c as i32).unwrap_or(0))
                }
            }
            81 => photo_scan_op(self.get(x)?.as_str()?)?,
            82 => {
                let dir = self.get(x)?.as_str()?;
                let search = self.get(y)?.as_str()?;
                let sort = self.get(z)?.as_str()?;
                let start = integer(self.get(self.more[0])?)?;
                let limit = integer(self.get(self.more[1])?)?;
                let snap = self.get(self.more[2])?.as_str()?;
                photo_window_op(dir, search, sort, start, limit, snap)?
            }
            83 => {
                let dir = self.get(x)?.as_str()?;
                let search = self.get(y)?.as_str()?;
                let sort = self.get(z)?.as_str()?;
                let id = self.get(self.more[0])?.as_str()?;
                photo_neighbors_op(dir, search, sort, id)?
            }
            84 => {
                let arr = self.get(x)?.as_array()?;
                let sep = self.get(y)?.as_str()?;
                let joined = arr.iter().map(text).collect::<Vec<_>>().join(sep);
                V::String(joined)
            }
            85 => V::String(std::env::var(if y == 1 {
                "AUTO_DIALOG_SAVE_RESULT"
            } else {
                "AUTO_DIALOG_OPEN_RESULT"
            }).unwrap_or_default()),
            86 => {
                let p = self.get(x)?.as_str()?;
                let base = std::path::Path::new(p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(p);
                V::String(base.to_owned())
            }
            87 => {
                let a = if y != 0 { self.get(y) } else { None };
                let b = if z != 0 { self.get(z) } else { None };
                let c = if self.more[0] != 0 { self.get(self.more[0]) } else { None };
                image_session_op(x, a, b, c)?
            }
            88 => {
                let args = [
                    if y != 0 { self.get(y) } else { None },
                    if z != 0 { self.get(z) } else { None },
                    if self.more[0] != 0 { self.get(self.more[0]) } else { None },
                    if self.more[1] != 0 { self.get(self.more[1]) } else { None },
                    if self.more[2] != 0 { self.get(self.more[2]) } else { None },
                    if self.more[3] != 0 { self.get(self.more[3]) } else { None },
                    if self.more[4] != 0 { self.get(self.more[4]) } else { None },
                    if self.more[5] != 0 { self.get(self.more[5]) } else { None },
                    if self.more[6] != 0 { self.get(self.more[6]) } else { None },
                    if self.more[7] != 0 { self.get(self.more[7]) } else { None },
                    if self.more[8] != 0 { self.get(self.more[8]) } else { None },
                ];
                code_editor_op(x, &args)?
            }
            89 => {
                let v = self.get(x)?;
                match v {
                    V::String(s) => serde_json::from_str::<V>(s).unwrap_or_else(|_| v.clone()),
                    _ => v.clone(),
                }
            }
            90 => {
                let a = if y != 0 { self.get(y) } else { None };
                console_op(x, a)?
            }
            91 => match x {
                0 => json!({"viewport_w": 1120, "viewport_h": 640, "scroll_x": 0, "scroll_y": 0}),
                1 => V::Bool(true),
                _ => return None,
            },
            92 => V::from(match x {
                0 => auto_host_runtime::native_std::frame::begin_ms(),
                1 => auto_host_runtime::native_std::frame::present_ms(),
                _ => return None,
            }),
            93 => V::from(self.get(x)?.as_str()?.len() as i32),
            94 => match x {
                0 => V::Bool(auto_host_runtime::native_std::re::test(
                    self.get(y)?.as_str()?, self.get(z)?.as_str()?
                )),
                1 => V::String(auto_host_runtime::native_std::re::replace(
                    self.get(y)?.as_str()?, self.get(z)?.as_str()?,
                    self.get(self.more[0])?.as_str()?, self.get(self.more[1])?.as_str()?
                )),
                _ => return None,
            },
            95 => {
                let args = [
                    if y != 0 { self.get(y) } else { None },
                    if z != 0 { self.get(z) } else { None },
                    if self.more[0] != 0 { self.get(self.more[0]) } else { None },
                    if self.more[1] != 0 { self.get(self.more[1]) } else { None },
                    if self.more[2] != 0 { self.get(self.more[2]) } else { None },
                ];
                diff_op(x, &args)?
            }
            96 => {
                let k = self.get(x)?.as_str()?.to_owned();
                let v = self.get(y)?.as_str()?.to_owned();
                env_overlay().lock().unwrap_or_else(|e| e.into_inner()).insert(k, v);
                V::Null
            }
            97 => match x {
                0 => self.get(y)?.get(self.get(z)?.as_str()?).cloned().unwrap_or(V::Null),
                1 => {
                    let idx = usize::try_from(integer(self.get(z)?)?).ok();
                    idx.and_then(|i| self.get(y)?.get(i).cloned()).unwrap_or(V::Null)
                }
                2 => V::from(match self.get(y)? {
                    V::Array(a) => a.len() as i32,
                    V::Object(m) => m.len() as i32,
                    _ => 0,
                }),
                3 => V::String(self.get(y)?.as_str().unwrap_or("").to_owned()),
                4 => V::from(self.get(y)?.as_i64().unwrap_or(0)),
                5 => V::Bool(self.get(y)?.as_str().is_some_and(|s| serde_json::from_str::<V>(s).is_ok())),
                6 => V::String(match self.get(y)? {
                    V::Null => "null",
                    V::Bool(_) => "bool",
                    V::Number(_) => "number",
                    V::String(_) => "string",
                    V::Array(_) => "array",
                    V::Object(_) => "object",
                }.to_owned()),
                7 => V::Bool(self.get(y)?.as_bool().unwrap_or(false)),
                8 => V::Array(
                    self.get(y)?
                        .as_object()
                        .map(|m| m.keys().map(|k| V::String(k.clone())).collect())
                        .unwrap_or_default(),
                ),
                _ => return None,
            },
            98 => match x {
                0 => V::String(local_clock_json_value()),
                1 => V::from(auto_native_std::time::now_sec()),
                2 => V::String(auto_native_std::time::local_timestamp()),
                3 => {
                    let arr = self.items.get_mut(y as usize)?.as_array_mut()?;
                    arr.sort_by(|a, b| text(a).cmp(&text(b)));
                    return Some(y);
                }
                4 => {
                    let ms = integer(self.get(y)?).unwrap_or(0).max(0) as u64;
                    std::thread::sleep(std::time::Duration::from_millis(ms));
                    V::Null
                }
                _ => return None,
            },
            99 => {
                let a = if y != 0 { self.get(y) } else { None };
                let b = if z != 0 { self.get(z) } else { None };
                let c = if self.more[0] != 0 { self.get(self.more[0]) } else { None };
                http_op(x, a, b, c)?
            }
            100 => match x {
                0 => {
                    let _ = clipboard_set(self.get(y)?.as_str()?);
                    V::Bool(true)
                }
                1 => V::String(clipboard_get()),
                2 => V::String(auto_native_std::rand::secure_hex(i64::from(integer(self.get(y)?)?))),
                3 => V::String(auto_native_std::rand::last_error()),
                4 => V::String(
                    std::env::var("XDG_DATA_HOME")
                        .or_else(|_| std::env::var("LOCALAPPDATA"))
                        .or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.local/share")))
                        .unwrap_or_else(|_| "/tmp".to_owned()),
                ),
                5 => V::String(self.get(y)?.as_str()?.to_uppercase()),
                6 => {
                    let s = self.get(y)?.as_str()?;
                    V::Bool(!s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                }
                _ => return None,
            },
            101 => {
                let a = if y != 0 { self.get(y) } else { None };
                let b = if z != 0 { self.get(z) } else { None };
                sqlite_op(x, a, b)?
            }
            102 => {
                let a = if y != 0 { self.get(y) } else { None };
                let b = if z != 0 { self.get(z) } else { None };
                let c = if self.more[0] != 0 { self.get(self.more[0]) } else { None };
                term_op(x, a, b, c)?
            }
            103 => match x {
                0 => V::String(auto_native_std::zip::list_json(self.get(y)?.as_str()?)),
                1 => V::String(auto_native_std::zip::read_text(
                    self.get(y)?.as_str()?,
                    self.get(z)?.as_str()?,
                    i64::from(integer(self.get(self.more[0])?)?),
                )),
                2 => V::from(auto_native_std::zip::extract_entry(
                    self.get(y)?.as_str()?,
                    self.get(z)?.as_str()?,
                    self.get(self.more[0])?.as_str()?,
                    i64::from(integer(self.get(self.more[1])?)?),
                )),
                _ => return None,
            },
            _ => return None,
        };
        Some(self.put(value))
    }

    fn checked(&mut self, op: i32, x: i32, y: i32, z: i32) -> i32 {
        self.steps += 1;
        if op == 41 && self.steps <= 20_000_000 {
            if let Some((items, slots, navigate, focus, mark)) = self.checkpoints.pop() {
                if self.failed {
                    self.items = items;
                    self.slots = slots;
                    self.navigate = navigate;
                    self.focus = focus;
                    self.writes.truncate(mark);
                    self.failed = false;
                    return 1;
                }
                return 0;
            }
            self.failed = true;
            return 1;
        }
        if !self.failed && self.steps <= 20_000_000 {
            if let Some(result) = self.apply(op, x, y, z) {
                return result;
            }
            if std::env::var_os("AACE_HOST_DEBUG").is_some() {
                eprintln!("[aace-host-fail] op={} x={}({:?}) y={}({:?}) z={}({:?}) ckpts={}",
                    op, x, self.get(x), y, self.get(y), z, self.get(z), self.checkpoints.len());
            }
        }
        self.failed = true;
        (op == 51) as i32
    }

    fn load(&mut self, model: &V, db: &V) {
        *self = Self::default();
        self.put(V::Null);
        for &(key, database) in FIELDS {
            let h = self.put(if database { &db[key] } else { &model[key] }.clone());
            self.slots.push(h);
        }
    }

    fn snapshot(&mut self) -> Option<(V,V)> {
        let mut out = [json!({}), json!({})];
        if self.failed || !self.checkpoints.is_empty() { return None; }
        for (i, &(key, database)) in FIELDS.iter().enumerate() {
            let h = self.slots[i];
            out[database as usize][key] = self.get(h)?.clone();
        }
        let [model, db] = out;
        if !valid_fields(&model, &db) { return None; }
        Some((model, db))
    }
}

fn enter(f: impl FnOnce()) -> Option<(V,V)> {
    f();
    let mut arena = heap(std::mem::take);
    let state = arena.snapshot()?;
    for (key, value) in arena.writes {
        storage_set(&key, &value);
    }
    Some(state)
}

fn arg(value: V) -> i32 {
    heap(|a| a.put(value))
}

fn slot(index: usize) -> i32 {
    heap(|a| a.slots[index])
}

fn field(index: usize) -> V {
    heap(|a| a.items[a.slots[index] as usize].clone())
}
