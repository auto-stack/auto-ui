//! Standard JSON-RPC 2.0 Language Server (`--lsp`) for AutoLang 2D Script 3.0 (`age2d.script3`).

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};

use ace_core::source::adapter::compile_language_source;
use ace_core::source::age_resources::CAP_AGE2D_SCRIPT3;
use ace_core::source::packages::PACKAGES_CAPABILITY;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
pub struct Script3FfiDoc {
    pub callee: &'static str,
    pub signature: &'static str,
    pub detail: &'static str,
}

pub const SCRIPT3_FFI_DOCS: &[Script3FfiDoc] = &[
    Script3FfiDoc { callee: "node2d.self_id", signature: "node2d.self_id() -> i32", detail: "Return the integer handle of the currently bound Node2D." },
    Script3FfiDoc { callee: "node2d.find", signature: "node2d.find(name: str) -> i32", detail: "Find a Node2D handle by node name (returns 0 if not found)." },
    Script3FfiDoc { callee: "node2d.get_x", signature: "node2d.get_x(id: i32) -> f32", detail: "Get world/local X coordinate of Node2D." },
    Script3FfiDoc { callee: "node2d.get_y", signature: "node2d.get_y(id: i32) -> f32", detail: "Get world/local Y coordinate of Node2D." },
    Script3FfiDoc { callee: "node2d.set_pos", signature: "node2d.set_pos(id: i32, x: f32, y: f32) -> bool", detail: "Set Node2D position (x, y)." },
    Script3FfiDoc { callee: "node2d.move_by", signature: "node2d.move_by(id: i32, dx: f32, dy: f32) -> bool", detail: "Translate Node2D by (dx, dy)." },
    Script3FfiDoc { callee: "node2d.get_vx", signature: "node2d.get_vx(id: i32) -> f32", detail: "Get Node2D X velocity." },
    Script3FfiDoc { callee: "node2d.get_vy", signature: "node2d.get_vy(id: i32) -> f32", detail: "Get Node2D Y velocity." },
    Script3FfiDoc { callee: "node2d.set_vel", signature: "node2d.set_vel(id: i32, vx: f32, vy: f32) -> bool", detail: "Set Node2D kinematic velocity (vx, vy)." },
    Script3FfiDoc { callee: "node2d.set_rot", signature: "node2d.set_rot(id: i32, rad: f32) -> bool", detail: "Set Node2D rotation in radians." },
    Script3FfiDoc { callee: "node2d.get_hp", signature: "node2d.get_hp(id: i32) -> i32", detail: "Get hit points of a Node2D actor." },
    Script3FfiDoc { callee: "node2d.set_hp", signature: "node2d.set_hp(id: i32, hp: i32) -> i32", detail: "Set hit points of a Node2D actor." },
    Script3FfiDoc { callee: "node2d.set_anim", signature: "node2d.set_anim(id: i32, clip: str) -> bool", detail: "Trigger named sprite animation clip." },
    Script3FfiDoc { callee: "node2d.set_visible", signature: "node2d.set_visible(id: i32, vis: bool) -> bool", detail: "Toggle Node2D visibility." },
    Script3FfiDoc { callee: "node2d.emit_signal", signature: "node2d.emit_signal(id: i32, sig: str) -> bool", detail: "Emit signal onto SignalBus2D and node listeners." },
    Script3FfiDoc { callee: "vec2.len", signature: "vec2.len(x: f32, y: f32) -> f32", detail: "Euclidean length sqrt(x^2 + y^2)." },
    Script3FfiDoc { callee: "vec2.dist", signature: "vec2.dist(ax: f32, ay: f32, bx: f32, by: f32) -> f32", detail: "Euclidean distance between (ax, ay) and (bx, by)." },
    Script3FfiDoc { callee: "vec2.angle", signature: "vec2.angle(dx: f32, dy: f32) -> f32", detail: "Angle atan2(dy, dx) in radians." },
    Script3FfiDoc { callee: "vec2.norm_x", signature: "vec2.norm_x(x: f32, y: f32) -> f32", detail: "Normalized X component of vector (x, y)." },
    Script3FfiDoc { callee: "vec2.norm_y", signature: "vec2.norm_y(x: f32, y: f32) -> f32", detail: "Normalized Y component of vector (x, y)." },
    Script3FfiDoc { callee: "vec2.lerp", signature: "vec2.lerp(a: f32, b: f32, t: f32) -> f32", detail: "Linear interpolation a + (b - a) * t." },
    Script3FfiDoc { callee: "vec2.clamp", signature: "vec2.clamp(v: f32, lo: f32, hi: f32) -> f32", detail: "Clamp v to [lo, hi]." },
    Script3FfiDoc { callee: "state.get_i32", signature: "state.get_i32(id: i32, key: str, def: i32) -> i32", detail: "Read persistent per-node i32 (persisted across save slots)." },
    Script3FfiDoc { callee: "state.set_i32", signature: "state.set_i32(id: i32, key: str, val: i32) -> i32", detail: "Write persistent per-node i32." },
    Script3FfiDoc { callee: "state.get_f32", signature: "state.get_f32(id: i32, key: str, def: f32) -> f32", detail: "Read persistent per-node f32." },
    Script3FfiDoc { callee: "state.set_f32", signature: "state.set_f32(id: i32, key: str, val: f32) -> f32", detail: "Write persistent per-node f32." },
    Script3FfiDoc { callee: "state.get_str", signature: "state.get_str(id: i32, key: str, def: str) -> str", detail: "Read persistent per-node string." },
    Script3FfiDoc { callee: "state.set_str", signature: "state.set_str(id: i32, key: str, val: str) -> bool", detail: "Write persistent per-node string." },
    Script3FfiDoc { callee: "state.has", signature: "state.has(id: i32, key: str) -> bool", detail: "Check if persistent key exists on Node2D." },
    Script3FfiDoc { callee: "state.remove", signature: "state.remove(id: i32, key: str) -> bool", detail: "Delete persistent key from Node2D." },
    Script3FfiDoc { callee: "phys2d.raycast_hit", signature: "phys2d.raycast_hit(ox: f32, oy: f32, dx: f32, dy: f32, max_dist: f32) -> bool", detail: "2D raycast hit test against solid colliders and actors." },
    Script3FfiDoc { callee: "phys2d.raycast_dist", signature: "phys2d.raycast_dist(ox: f32, oy: f32, dx: f32, dy: f32, max_dist: f32) -> f32", detail: "Closest hit distance along 2D ray (returns max_dist on miss)." },
    Script3FfiDoc { callee: "phys2d.overlap_circle_count", signature: "phys2d.overlap_circle_count(cx: f32, cy: f32, r: f32) -> i32", detail: "Count visible actors within circle (cx, cy, r)." },
    Script3FfiDoc { callee: "phys2d.nearest_tag_id", signature: "phys2d.nearest_tag_id(cx: f32, cy: f32, r: f32, tag: str) -> i32", detail: "Find closest visible actor matching tag/name inside radius r." },
    Script3FfiDoc { callee: "coro.wait_frames", signature: "coro.wait_frames(id: i32, tag: str, frames: i32) -> bool", detail: "Suspend named coroutine on Node2D for N frames." },
    Script3FfiDoc { callee: "coro.wait_sec", signature: "coro.wait_sec(id: i32, tag: str, sec: f32) -> bool", detail: "Suspend named coroutine on Node2D for sec seconds." },
    Script3FfiDoc { callee: "coro.stage", signature: "coro.stage(id: i32, tag: str) -> i32", detail: "Read persisted coroutine stage index." },
    Script3FfiDoc { callee: "coro.set_stage", signature: "coro.set_stage(id: i32, tag: str, s: i32) -> i32", detail: "Update persisted coroutine stage index." },
    Script3FfiDoc { callee: "coro.is_ready", signature: "coro.is_ready(id: i32, tag: str) -> bool", detail: "True once frame/second wait timer has reached zero." },
    Script3FfiDoc { callee: "coro.reset", signature: "coro.reset(id: i32, tag: str) -> bool", detail: "Reset coroutine wait timer and stage." },
    Script3FfiDoc { callee: "fx2d.spawn_burst", signature: "fx2d.spawn_burst(x: f32, y: f32, preset: str, count: i32) -> bool", detail: "Burst particle emitter at world (x, y)." },
    Script3FfiDoc { callee: "fx2d.camera_shake", signature: "fx2d.camera_shake(amp: f32, sec: f32) -> bool", detail: "Add camera trauma shake." },
    Script3FfiDoc { callee: "fx2d.play_sfx", signature: "fx2d.play_sfx(cue: str, vol: f32) -> bool", detail: "Queue audio cue playback." },
    Script3FfiDoc { callee: "fx2d.flash_tint", signature: "fx2d.flash_tint(id: i32, hex_rgb: str, sec: f32) -> bool", detail: "Tint/flash target Node2D with #RRGGBB color." },
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspDiagnostic {
    pub line: u32,
    pub character: u32,
    pub end_line: u32,
    pub end_character: u32,
    pub severity: u32,
    pub code: String,
    pub message: String,
}

pub fn byte_offset_to_lsp_pos(text: &str, offset: usize) -> (u32, u32) {
    let clamped = offset.min(text.len());
    let mut line = 0u32;
    let mut col = 0u32;
    for (idx, ch) in text.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    (line, col)
}

pub fn lsp_pos_to_byte_offset(text: &str, target_line: u32, target_char: u32) -> usize {
    let mut line = 0u32;
    let mut col = 0u32;
    for (idx, ch) in text.char_indices() {
        if line == target_line && col == target_char {
            return idx;
        }
        if ch == '\n' {
            if line == target_line {
                return idx;
            }
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    text.len()
}

fn word_at_offset(text: &str, offset: usize) -> String {
    let bytes = text.as_bytes();
    let clamped = offset.min(bytes.len());
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'.';
    let mut start = clamped;
    while start > 0 && is_ident(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = clamped;
    while end < bytes.len() && is_ident(bytes[end]) {
        end += 1;
    }
    String::from_utf8_lossy(&bytes[start..end]).into_owned()
}

#[derive(Default)]
pub struct ScriptLspServer {
    pub docs: BTreeMap<String, String>,
    pub shutdown_requested: bool,
    pub exit_requested: bool,
}

impl ScriptLspServer {
    pub fn check_source(&self, uri: &str, text: &str) -> Vec<LspDiagnostic> {
        let caps = [
            PACKAGES_CAPABILITY.to_string(),
            "ac.runtime.text.v1".to_string(),
            CAP_AGE2D_SCRIPT3.to_string(),
        ];
        match compile_language_source(text, uri, &caps) {
            Ok(_) => Vec::new(),
            Err(diags) => diags
                .into_iter()
                .map(|d| {
                    let (sl, sc) = byte_offset_to_lsp_pos(text, d.span.start);
                    let (el, ec) = byte_offset_to_lsp_pos(text, d.span.end.max(d.span.start));
                    LspDiagnostic {
                        line: sl,
                        character: sc,
                        end_line: el,
                        end_character: ec.max(sc + 1),
                        severity: 1,
                        code: d.code,
                        message: d.message,
                    }
                })
                .collect(),
        }
    }

    pub fn completion_items(&self, prefix: &str) -> Vec<Value> {
        let clean = prefix.trim();
        let mut items: Vec<Value> = SCRIPT3_FFI_DOCS
            .iter()
            .filter(|doc| clean.is_empty() || doc.callee.starts_with(clean) || doc.callee.contains(clean))
            .map(|doc| {
                json!({
                    "label": doc.callee,
                    "kind": 3,
                    "detail": doc.signature,
                    "documentation": doc.detail,
                })
            })
            .collect();
        for kw in ["fn", "let", "mut", "if", "else", "while", "for", "return", "str", "int", "f32", "bool"] {
            if clean.is_empty() || kw.starts_with(clean) {
                items.push(json!({
                    "label": kw,
                    "kind": 14,
                    "detail": "AutoLang keyword",
                }));
            }
        }
        items
    }

    pub fn hover_for(&self, uri: &str, line: u32, character: u32) -> Option<Value> {
        let text = self.docs.get(uri)?;
        let off = lsp_pos_to_byte_offset(text, line, character);
        let word = word_at_offset(text, off);
        let doc = SCRIPT3_FFI_DOCS.iter().find(|d| d.callee == word)?;
        Some(json!({
            "contents": {
                "kind": "markdown",
                "value": format!("```auto\n{}\n```\n{}", doc.signature, doc.detail),
            }
        }))
    }

    pub fn handle_message(&mut self, msg: &Value) -> Vec<Value> {
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
        let mut out = Vec::new();

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "capabilities": {
                                "textDocumentSync": 1,
                                "completionProvider": {
                                    "triggerCharacters": ["."],
                                },
                                "hoverProvider": true,
                            },
                            "serverInfo": {
                                "name": "age-2d-studio-lsp",
                                "version": "0.15.0",
                            }
                        }
                    }));
                }
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown_requested = true;
                if let Some(req_id) = id {
                    out.push(json!({ "jsonrpc": "2.0", "id": req_id, "result": Value::Null }));
                }
            }
            "exit" => {
                self.exit_requested = true;
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.get("textDocument") {
                    let uri = td.get("uri").and_then(Value::as_str).unwrap_or("untitled.at").to_string();
                    let text = td.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                    let diags = self.check_source(&uri, &text);
                    self.docs.insert(uri.clone(), text);
                    out.push(Self::diagnostics_notification(&uri, &diags));
                }
            }
            "textDocument/didChange" => {
                let uri = params
                    .pointer("/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("untitled.at")
                    .to_string();
                if let Some(text) = params
                    .get("contentChanges")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.last())
                    .and_then(|c| c.get("text"))
                    .and_then(Value::as_str)
                {
                    let diags = self.check_source(&uri, text);
                    self.docs.insert(uri.clone(), text.to_string());
                    out.push(Self::diagnostics_notification(&uri, &diags));
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params.pointer("/textDocument/uri").and_then(Value::as_str) {
                    self.docs.remove(uri);
                    out.push(Self::diagnostics_notification(uri, &[]));
                }
            }
            "textDocument/completion" => {
                let uri = params
                    .pointer("/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let line = params.pointer("/position/line").and_then(Value::as_u64).unwrap_or(0) as u32;
                let ch = params.pointer("/position/character").and_then(Value::as_u64).unwrap_or(0) as u32;
                let prefix = self
                    .docs
                    .get(uri)
                    .map(|t| {
                        let off = lsp_pos_to_byte_offset(t, line, ch);
                        word_at_offset(t, off)
                    })
                    .unwrap_or_default();
                let items = self.completion_items(&prefix);
                if let Some(req_id) = id {
                    out.push(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "isIncomplete": false,
                            "items": items,
                        }
                    }));
                }
            }
            "textDocument/hover" => {
                let uri = params
                    .pointer("/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let line = params.pointer("/position/line").and_then(Value::as_u64).unwrap_or(0) as u32;
                let ch = params.pointer("/position/character").and_then(Value::as_u64).unwrap_or(0) as u32;
                let res = self.hover_for(uri, line, ch).unwrap_or(Value::Null);
                if let Some(req_id) = id {
                    out.push(json!({ "jsonrpc": "2.0", "id": req_id, "result": res }));
                }
            }
            _ => {
                if let Some(req_id) = id {
                    out.push(json!({ "jsonrpc": "2.0", "id": req_id, "result": Value::Null }));
                }
            }
        }
        out
    }

    fn diagnostics_notification(uri: &str, diags: &[LspDiagnostic]) -> Value {
        let items: Vec<Value> = diags
            .iter()
            .map(|d| {
                json!({
                    "range": {
                        "start": { "line": d.line, "character": d.character },
                        "end": { "line": d.end_line, "character": d.end_character },
                    },
                    "severity": d.severity,
                    "code": d.code,
                    "source": "age2d-lsp",
                    "message": d.message,
                })
            })
            .collect();
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": uri,
                "diagnostics": items,
            }
        })
    }
}

pub fn read_content_length_frame<R: BufRead>(reader: &mut R) -> Result<Option<Value>, String> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(|e| format!("read header: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_length = rest.trim().parse::<usize>().ok();
        }
    }
    let len = content_length.ok_or_else(|| "missing Content-Length header".to_string())?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).map_err(|e| format!("read body: {e}"))?;
    let val: Value = serde_json::from_slice(&buf).map_err(|e| format!("invalid json: {e}"))?;
    Ok(Some(val))
}

pub fn write_content_length_frame<W: Write>(writer: &mut W, val: &Value) -> Result<(), String> {
    let body = serde_json::to_vec(val).map_err(|e| format!("serialize json: {e}"))?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes()).map_err(|e| format!("write header: {e}"))?;
    writer.write_all(&body).map_err(|e| format!("write body: {e}"))?;
    writer.flush().map_err(|e| format!("flush: {e}"))?;
    Ok(())
}

pub fn run_stdio() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());
    let mut server = ScriptLspServer::default();

    while let Some(msg) = read_content_length_frame(&mut reader)? {
        for resp in server.handle_message(&msg) {
            write_content_length_frame(&mut writer, &resp)?;
        }
        if server.exit_requested {
            break;
        }
    }
    Ok(())
}
