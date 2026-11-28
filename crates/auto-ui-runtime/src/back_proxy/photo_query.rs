//! PLAN-1135: JSON arm of the ordered photo reads.
//!
//! The loopback proxy and the in-process checked backend both answer
//! `/api/photos/window` and `/api/photos/neighbors` here, from the same
//! authorized photo registration the scan, thumbnail and original routes use.
//! Refusals are business values with HTTP 200: a checked merged client turns
//! any other status into a host-level error the application cannot observe.
//!
//! A generated client posts its record parameter by name (`{"req": {...}}`);
//! the bare request object is accepted too.

use super::{ParsedRequest, ProxyReply, error_json};
use auto_media_core::photo_service::{
    PhotoEntry, PhotoNeighbors, PhotoQueryService, PhotoWindow, Query, START_MAX, Sort,
    WINDOW_LIMIT_MAX, WindowRequest, WindowStatus, date_label, display_title, human_size,
};
use std::sync::{Arc, Mutex};

pub(crate) const WINDOW_PATH: &str = "/api/photos/window";
pub(crate) const NEIGHBORS_PATH: &str = "/api/photos/neighbors";

pub(crate) fn is_query_path(sub_path: &str) -> bool {
    matches!(sub_path, WINDOW_PATH | NEIGHBORS_PATH)
}

/// `None` when `sub_path` is not a query path.
pub(crate) fn reply(
    query: &Arc<Mutex<PhotoQueryService>>,
    app_id: &str,
    base: &str,
    sub_path: &str,
    req: &ParsedRequest,
) -> Option<ProxyReply> {
    if !is_query_path(sub_path) {
        return None;
    }
    if req.method != "POST" {
        return Some(ProxyReply::json(
            405,
            error_json("photo query needs POST with a JSON body"),
        ));
    }
    let text = match std::str::from_utf8(&req.body) {
        Ok(text) => text,
        Err(_) => {
            return Some(ProxyReply::json(
                400,
                error_json("photo query body is not UTF-8"),
            ));
        }
    };
    let body = match request_object(text) {
        Some(body) => body,
        None => {
            return Some(ProxyReply::json(
                400,
                error_json("photo query body is not a JSON object"),
            ));
        }
    };
    let mut query = query.lock().unwrap_or_else(|error| error.into_inner());
    let item = |entry: &PhotoEntry| item_json(app_id, base, entry);
    Some(match sub_path {
        WINDOW_PATH => {
            let window = read_window(&mut query, &body);
            let items: Vec<serde_json::Value> = window.items.iter().map(item).collect();
            json(
                200,
                serde_json::json!({
                    "status": window.status.as_str(),
                    "start": window.start,
                    "items": items,
                    "total": window.total,
                    "has_more": window.has_more,
                    "snapshot": window.snapshot,
                }),
            )
        }
        _ => {
            let neighbors = read_neighbors(&mut query, &body);
            // The declared answer has no optional fields: an end of the order
            // and an unknown photo are spelled with "" and 0, as the generated
            // backend's own body does (a null read through a `str` field traps).
            json(
                200,
                serde_json::json!({
                    "status": neighbors.status.as_str(),
                    "prev": neighbors.prev.unwrap_or_default(),
                    "next": neighbors.next.unwrap_or_default(),
                    "position": neighbors.position.unwrap_or(0),
                    "total": neighbors.total,
                    "snapshot": neighbors.snapshot,
                }),
            )
        }
    })
}

/// The request object: the body itself, or the single record it wraps.
fn request_object(text: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?.clone();
    if !object.contains_key("query") && object.len() == 1 {
        if let Some(inner) = object.values().next().and_then(|value| value.as_object()) {
            return Some(inner.clone());
        }
    }
    Some(object)
}

fn text_field<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<&'a str> {
    object.get(key).and_then(|value| value.as_str())
}

fn int_field(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<i64> {
    object.get(key).and_then(|value| value.as_i64())
}

/// `None` when the query is not spelled by the contract. The query is the body's
/// `query` object, or its own `dir` / `search` / `sort` fields (the endpoints take
/// plain parameters: a record parameter has no checked-lane binding, PLAN-1135).
fn read_query(body: &serde_json::Map<String, serde_json::Value>) -> Option<Query> {
    let inner = match body.get("query") {
        Some(serde_json::Value::Object(inner)) => inner,
        Some(serde_json::Value::Null) | None => body,
        Some(_) => return None,
    };
    let dir = text_field(inner, "dir")?;
    let search = text_field(inner, "search")?;
    let sort = Sort::parse(text_field(inner, "sort")?)?;
    Some(Query {
        dir: dir.to_string(),
        search: search.to_string(),
        sort,
    })
}

fn read_window(
    query: &mut PhotoQueryService,
    body: &serde_json::Map<String, serde_json::Value>,
) -> PhotoWindow {
    let refused = |start| PhotoWindow {
        status: WindowStatus::InvalidRange,
        start,
        items: Vec::new(),
        total: 0,
        has_more: false,
        snapshot: String::new(),
    };
    let (Some(start), Some(limit)) = (int_field(body, "start"), int_field(body, "limit")) else {
        return refused(0);
    };
    if !(0..=START_MAX).contains(&start) || !(1..=WINDOW_LIMIT_MAX).contains(&limit) {
        return refused(start.max(0) as usize);
    }
    let Some(query_text) = read_query(body) else {
        return refused(start as usize);
    };
    // A client that has not adopted a version yet sends an empty snapshot.
    let snapshot = match body.get("snapshot") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(snapshot)) => {
            Some(snapshot.clone()).filter(|snapshot| !snapshot.is_empty())
        }
        Some(_) => return refused(start as usize),
    };
    query.window(&WindowRequest {
        query: query_text,
        start,
        limit,
        snapshot,
    })
}

fn read_neighbors(
    query: &mut PhotoQueryService,
    body: &serde_json::Map<String, serde_json::Value>,
) -> PhotoNeighbors {
    let refused = || PhotoNeighbors {
        status: WindowStatus::InvalidRange,
        prev: None,
        next: None,
        position: None,
        total: 0,
        snapshot: String::new(),
    };
    let (Some(query_text), Some(id)) = (read_query(body), text_field(body, "id")) else {
        return refused();
    };
    query.neighbors(&query_text, id)
}

/// One listed photo as the gallery card and viewer read it. Urls are absolute
/// for the same reason the scan route sends absolute values.
fn item_json(app_id: &str, base: &str, entry: &PhotoEntry) -> serde_json::Value {
    serde_json::json!({
        "id": entry.id,
        "title": display_title(&entry.name),
        "date": date_label(entry.mtime),
        "size_str": human_size(entry.bytes),
        "width": entry.width,
        "height": entry.height,
        "sort_key": entry.mtime,
        "thumb_url": format!("{base}/apps/{app_id}/api/photos/thumb/{}", entry.id),
        "full_url": format!("{base}/apps/{app_id}/api/photos/full/{}", entry.id),
    })
}

fn json(status: u16, value: serde_json::Value) -> ProxyReply {
    ProxyReply::json(status, value.to_string())
}
