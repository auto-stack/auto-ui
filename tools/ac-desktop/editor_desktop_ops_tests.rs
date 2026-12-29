//! Standalone rustc --test target with the same native SDK as Edit.
//! Run with --test-threads=1, AUTO_FRAME_BENCH=1 and unused private
//! AUTO_APE_ROOT and AUTO_EDIT_STATE_DIR under an isolated working directory.
mod __ac_desktop_ops {
    include!("editor_desktop_ops.rs");
}
use __ac_desktop_ops::*;
use auto_ui_runtime::ui::{code_editor as ce, frame_bench, scroll};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

fn private_dir() -> PathBuf {
    let root = std::env::current_dir().unwrap();
    assert_eq!(std::env::var_os("AUTO_APE_ROOT").unwrap(), root.join("ape"));
    assert_eq!(
        std::env::var_os("AUTO_EDIT_STATE_DIR").unwrap(),
        root.join("state")
    );
    ce::ensure_font_system_call();
    root
}

fn parsed(raw: String) -> Value {
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{e}: {raw}"))
}

fn register(key: &str, text: &str) {
    let _ = ce::code_editor(&ce::storage_key(key), &ce::CodeEditorConfig::default());
    assert!(ce::code_editor_set_text(key, text));
}

#[test]
fn registered_buffer_file_cursor_delta_and_snapshot() {
    let dir = private_dir();
    let file = dir.join("snapshot.txt");
    fs::write(&file, "abc\n中文").unwrap();
    let key = "ac-left";
    register(key, "old");
    register("ac-right", "abc\n中文");
    assert_eq!(editor_load_file(key, file.to_str().unwrap()), 10);
    assert_eq!(editor_load_file("unregistered", file.to_str().unwrap()), -1);
    assert!(editor_set_cursor(key, -2, 1));
    let (line, col, _) = ce::code_editor_cursor(key).unwrap();
    assert_eq!((line, col), (0, 1));
    let before = parsed(diff_snapshots(key, "ac-right"));
    let _ = editor_delta(key);
    assert!(editor_edit(key, -2, 1, "A"));
    assert_eq!(ce::code_editor_text(key).unwrap(), "Abc\n中文");
    let delta = parsed(editor_delta(&ce::storage_key(key)));
    assert_eq!(delta["deltas"][0]["replacement"], "A");
    assert_eq!(parsed(editor_delta(key))["deltas"], json!([]));
    let after = parsed(diff_snapshots(key, "ac-right"));
    assert_ne!(before, after, "{before}");
    // Structured writes use UTF-8 byte offsets, not character offsets.
    assert!(!editor_edit(key, 4, 5, "X"));
    assert_eq!(ce::code_editor_text(key).unwrap(), "Abc\n中文");
    assert_eq!(parsed(editor_delta(key))["deltas"], json!([]));
    assert!(!editor_edit("absent", 0, 0, "x"));
}

#[test]
fn managed_document_backup_edits_search_and_conflict() {
    let root = private_dir();
    let file = root.join("managed.txt");
    fs::write(&file, "one\ntwo").unwrap();
    let key = "ac-doc";
    let meta = json!({"v":1,"request_id":1,"doc_id":77,"gen":1,"path":file});
    assert!(editor_document_open(key, &meta.to_string()));
    let loaded = parsed(editor_document_load(key, &meta.to_string()));
    assert_eq!(loaded["status"], "ok", "{loaded}");
    assert_eq!(
        parsed(editor_disk_stamp(file.to_str().unwrap()))["exists"],
        true
    );
    let initial = parsed(editor_document_state(key));
    let request = json!({"v":1,"request_id":2,"revision":initial["revision"],"source":"lsp_format",
        "edits":[{"start":0,"end":3,"new_text":"新"}]});
    let edit = parsed(editor_apply_edits(key, &request.to_string()));
    assert_eq!(edit["status"], "ok", "{edit}");
    assert_ne!(
        parsed(editor_apply_edits(key, &request.to_string()))["status"],
        "ok"
    );
    assert_eq!(ce::code_editor_text(key).unwrap(), "新\ntwo");
    // M5 apply_edits explicitly owns a single undo record. The lower-level
    // programmatic rewrite above is also used for BOM removal during load.
    assert!(ce::code_editor_undo(key));
    assert_eq!(ce::code_editor_text(key).unwrap(), "one\ntwo");
    assert!(ce::code_editor_redo(key));
    assert_eq!(ce::code_editor_text(key).unwrap(), "新\ntwo");
    let search = parsed(editor_search(key, r#"{"action":"status"}"#));
    assert_eq!(search["count"], 0, "{search}");
    let backup = json!({"v":1,"action":"backup","request_id":3,"doc_id":77,"gen":1,"key":key,
        "ws_dir":root,"path":file,"title":"managed.txt","bom":false,"eol":"lf","disk_stamp":loaded["stamp"]});
    let draft = parsed(editor_draft(key, &backup.to_string()));
    assert_eq!(draft["status"], "ok", "{draft}");
    assert_eq!(fs::read_to_string(&file).unwrap(), "one\ntwo");
    let save = |id, baseline: &Value| {
        let request = json!({"v":1,"request_id":id,"doc_id":77,"gen":1,"mode":"save","path":file,
            "expected_revision":parsed(editor_document_state(key))["revision"],"bom":false,"eol":"lf",
            "expected":{"mode":"match","len":baseline["disk_len"],"mtime_ns":baseline["disk_mtime"],
                        "identity":baseline["disk_identity"]}});
        parsed(editor_document_save(key, &request.to_string()))
    };
    let saved = save(4, &loaded);
    assert_eq!(saved["status"], "ok", "{saved}");
    assert_eq!(fs::read_to_string(&file).unwrap(), "新\ntwo");
    fs::write(&file, "changed outside editor").unwrap();
    assert!(editor_edit(key, 0, 0, "local"));
    assert_eq!(save(5, &saved)["status"], "conflict");
    assert_eq!(fs::read_to_string(&file).unwrap(), "changed outside editor");
    assert!(editor_document_close(key));
    assert!(ce::code_editor_text(key).is_none());
}

#[test]
fn scroll_queue_frame_clock_and_empty_recent_guard() {
    let handle = "ac-scroll";
    scroll::bind_controller(handle, "pane");
    scroll::note_controller_state(handle, (0., 0.), (100., 100.), (400., 400.));
    assert!(scroll_to(handle, "x", 13.25));
    assert!(scroll_to(handle, "y", 72.5));
    let (queue, _) = scroll::drain_resolved_intents();
    assert_eq!(queue, [(handle.to_owned(), "pane".to_owned(), 13.25, 72.5)]);
    assert!(!shell_add_recent(""));
    frame_bench::note_frame_begin();
    let start = frame_begin_ms();
    std::thread::sleep(std::time::Duration::from_millis(12));
    frame_bench::note_frame_present();
    assert!(frame_present_ms() > start);
}

#[test]
fn isolated_ape_catalog_and_missing_provider_responses() {
    let root = private_dir();
    let key = "ac-plugins";
    let file = root.join("ape-doc.txt");
    fs::write(&file, "a\nb").unwrap();
    let path = file.to_str().unwrap();
    register(key, "a\nb");
    let state = parsed(editor_ape_state());
    assert!(state.as_object().is_some_and(|v| !v.is_empty()), "{state}");
    let refresh = parsed(editor_ape_action(r#"{"op":"refresh"}"#));
    assert_eq!(refresh["ok"], true, "{refresh}");
    assert!(parsed(editor_ape_outline(key)).is_array());
    let bad = "missing.uncatalogued";
    for raw in [
        editor_ape_diff_catalog(),
        editor_ape_diff(path, path, -1, bad, "", false),
        editor_ape_task_catalog(),
        editor_ape_syntax_viewport(key, -1, 2, ""),
        editor_ape_folding(key, 0, 2),
        editor_ape_decorations(key, 0, 2),
        editor_ape_lsp_symbols(key, path),
        editor_ape_lsp_navigate(key, path, "definition", 0, 0),
        editor_ape_lsp_format(key, path, 0, true),
        editor_ape_doc_event(key, "open", path),
    ] {
        let report = parsed(raw);
        assert!(report.is_array() || report.is_object(), "{report}");
        assert!(!report.to_string().contains("editor not found"), "{report}");
    }
    for raw in [
        editor_ape_tab_open(bad, bad, "{}"),
        editor_ape_tab_event(bad, "click", "{}"),
        editor_ape_tab_view(bad),
        editor_ape_tab_close(bad),
        editor_ape_task_run(bad, bad, "[]", root.to_str().unwrap()),
        editor_ape_task_poll(bad, -1),
        editor_ape_task_cancel(bad),
    ] {
        let response = parsed(raw);
        assert!(response.is_object() && response["ok"] != true, "{response}");
    }
}
