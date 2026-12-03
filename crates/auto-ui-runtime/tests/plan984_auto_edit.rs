//! PLAN-984 B-EDIT 永久回归与独立仓 `auto-edit` 验收测试。
//!
//! 分两层：
//! 1. 日常快速回归（默认执行）：
//!    - `p984_base_defaults_js_has_no_double_commas`：校验 `render_defaults_js` 生成合法 JSON/JS；
//!    - `p984_package_timer_legacy_tick_and_editor_change_with_args`：校验包车道兼容
//!      `.Tick` + `var interval` 定时器与带参 `code_editor` `oninput: .SrcChanged(i)`；
//!    - `p984_standalone_auto_edit_back_all_16_endpoints_merged_and_split`：在存在兄弟仓
//!      `../auto-edit/specs/auto-edit/src/back/api.at` 时，通过正式 `FileBackendSession`
//!      （进程内 merged + 回环 HTTP split）逐一复验全部 16 个后端端点。
//! 2. 完整独立仓 `auto-edit` 桌面 + 52MB 分页 rope + 多窗口 + Split + A2Vue 验收（`#[ignore]`，
//!    因全量独立编辑器约 25s release 编译，显式用 `--release --ignored` 执行）。
#![cfg(feature = "ace-bridge")]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ace_core::source::packages::PackageModuleInput;
use auto_ui_runtime::back_proxy::{
    self, native_json_for_tests, open_checked_file_session, BackProxyConfig, SessionSpec,
};
use auto_ui_runtime::ui::ace_node_desktop::{
    install_bridge, with_bridge, AceNodeDesktopWindow, NodeDesktopBridge, NodeDesktopMsg,
};
use auto_ui_runtime::ui::ace_package_sfc::generate_linked_front_sfc;
use auto_ui_runtime::ui::code_editor::{self as ce, code_editor_edit, code_editor_text};
use auto_ui_runtime::ui::view::PopoverAnchor;
use auto_ui_runtime::ui::{Component, View};

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn standalone_auto_edit_root() -> Option<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../../auto-edit/specs/auto-edit"),
        PathBuf::from("D:/autostack/auto-edit/specs/auto-edit"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("src/front/app.at").is_file() && p.join("src/back/api.at").is_file())
}

#[test]
fn p984_base_defaults_js_has_no_double_commas() {
    let js = auto_ui_compiler::style::base_defaults::render_defaults_js();
    assert!(
        !js.contains(",,"),
        "render_defaults_js emitted invalid double comma:\n{js}"
    );
    let parsed: serde_json::Value =
        serde_json::from_str(&js).expect("render_defaults_js must emit valid JSON object literal");
    assert!(parsed.is_object() && !parsed.as_object().unwrap().is_empty());
}

fn field_val<'a>(
    ev: &'a serde_json::Value,
    session: i32,
    inst: usize,
    name: &str,
) -> Option<&'a serde_json::Value> {
    let row = ev["sessions"]
        .as_array()?
        .iter()
        .find(|r| r["id"].as_i64() == Some(session as i64))?;
    let fields = row["package_states"].as_array()?.get(inst)?.as_array()?;
    fields
        .iter()
        .find(|f| f[0].as_str() == Some(name))
        .map(|f| &f[1])
}

fn find_editor_on_change(view: &View<NodeDesktopMsg>, want_key: &str) -> Option<NodeDesktopMsg> {
    match view {
        View::CodeEditor { key, on_change, .. } if key == want_key => on_change.clone(),
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::List {
            items: children, ..
        } => children
            .iter()
            .find_map(|c| find_editor_on_change(c, want_key)),
        View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::FocusTarget { child, .. }
        | View::Button {
            content: Some(child),
            ..
        }
        | View::MouseArea { content: child, .. } => find_editor_on_change(child, want_key),
        View::Popover {
            anchor, content, ..
        } => {
            if let PopoverAnchor::Widget(v) = anchor {
                if let Some(m) = find_editor_on_change(v, want_key) {
                    return Some(m);
                }
            }
            find_editor_on_change(content, want_key)
        }
        _ => None,
    }
}

#[test]
fn p984_package_timer_legacy_tick_and_editor_change_with_args() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let app_src = r#"widget App {
    model {
        var interval int = 25
        var ticks int = 0
        var last_idx int = -1
    }
    msg { Tick, SrcChanged(int) }
    on {
        .Tick -> { .ticks = .ticks + 1 }
        .SrcChanged(i) -> { .last_idx = i }
    }
    view {
        col {
            code_editor (key: "p984-unit-ed", lang: "auto") {
                content: "hello"
                oninput: .SrcChanged(7)
            }
        }
    }
}
"#;
    let units = vec![PackageModuleInput {
        package: "fixture".into(),
        version: "1.0.0".into(),
        id: "app".into(),
        source: app_src.into(),
        provider: None,
    }];
    let mut bridge =
        NodeDesktopBridge::load_package(units, "fixture::app", 1).expect("load package");
    let session = bridge.open().expect("open session");
    install_bridge(bridge);
    let mut window = AceNodeDesktopWindow::default();

    // 1) Legacy `.Tick` + `var interval int = 25` must fire automatically on BridgeTick.
    std::thread::sleep(Duration::from_millis(60));
    window.on(NodeDesktopMsg::BridgeTick);
    let ev = with_bridge(|b| b.evidence()).unwrap();
    let ticks = field_val(&ev, session, 0, "ticks")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    assert!(ticks >= 1, "legacy Tick timer did not fire (ticks={ticks})");

    // 2) `code_editor` `oninput: .SrcChanged(7)` must carry its authored arg `7`.
    let on_change = find_editor_on_change(&window.view(), "p984-unit-ed")
        .expect("code_editor on_change message");
    window.on(on_change);
    window.on(NodeDesktopMsg::BridgeTick);
    let ev = with_bridge(|b| b.evidence()).unwrap();
    assert_eq!(
        field_val(&ev, session, 0, "last_idx").and_then(|v| v.as_i64()),
        Some(7),
        "EditorChange did not forward authored arg 7 to SrcChanged(i)"
    );
    with_bridge(|b| b.close_session()).unwrap().unwrap();
}

#[test]
fn p984_standalone_auto_edit_back_all_16_endpoints_merged_and_split() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(edit_root) = standalone_auto_edit_root() else {
        eprintln!(
            "p984_standalone_auto_edit_back_all_16: skipped (standalone auto-edit repo absent)"
        );
        return;
    };
    let back_entry = edit_root.join("src/back/api.at");
    let tmp = std::env::temp_dir().join(format!("p984_back16_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let dir_a = tmp.join("dir_a");
    let dir_b = tmp.join("dir_b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    let file_a = dir_a.join("sample.txt");
    let file_b = dir_b.join("sample.txt");
    let copied = tmp.join("copied.txt");
    std::fs::write(&file_a, "alpha one\nalpha two\ncommon line\n").unwrap();
    std::fs::write(&file_b, "alpha one\nbeta two\ncommon line\nextra\n").unwrap();
    std::env::set_var("AUTO_PROJECT_DIR", tmp.to_string_lossy().as_ref());
    std::env::set_var("P984_BACK_PROBE_ENV", "ok-984");

    // Register two real code_editor buffers for `diff_buffers` endpoint (#16).
    ce::ensure_font_system_call();
    let sk_a = ce::storage_key("p984-buf-a");
    let sk_b = ce::storage_key("p984-buf-b");
    ce::code_editor(&sk_a, &ce::CodeEditorConfig::default());
    ce::code_editor(&sk_b, &ce::CodeEditorConfig::default());
    ce::code_editor_set_text(&sk_a, "one\ntwo\nthree\n");
    ce::code_editor_set_text(&sk_b, "one\nTWO\nthree\n");

    let spec = SessionSpec {
        app_id: "p984-edit-back".into(),
        back_entry: back_entry.clone(),
    };
    let merged = open_checked_file_session(spec.clone()).expect("open merged back session");

    let fa = file_a.to_string_lossy().replace('\\', "/");
    let fb = file_b.to_string_lossy().replace('\\', "/");
    let da = dir_a.to_string_lossy().replace('\\', "/");
    let db = dir_b.to_string_lossy().replace('\\', "/");
    let cp = copied.to_string_lossy().replace('\\', "/");
    let tmp_s = tmp.to_string_lossy().replace('\\', "/");

    let m_get = |path: &str, q: serde_json::Value| -> serde_json::Value {
        let target = if q.is_null() {
            path.to_string()
        } else {
            format!("{path}?{q}")
        };
        let raw = native_json_for_tests(&merged, "auto.http.get-json.v1", &target, None)
            .unwrap_or_else(|e| panic!("merged GET {path} failed: {e}"));
        serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("invalid JSON for {path}: {raw} ({e})"))
    };
    let m_post = |path: &str, body: serde_json::Value| -> serde_json::Value {
        let raw = native_json_for_tests(
            &merged,
            "auto.http.post-json.v1",
            path,
            Some(&body.to_string()),
        )
        .unwrap_or_else(|e| panic!("merged POST {path} failed: {e}"));
        serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("invalid JSON for {path}: {raw} ({e})"))
    };

    // Verify all 16 endpoints on merged in-process session:
    assert_eq!(
        m_get("/api/ws_root", serde_json::Value::Null).as_str(),
        Some(tmp.to_string_lossy().as_ref())
    );
    assert!(
        m_get("/api/tree", serde_json::json!({"path": tmp_s, "depth": 2}))
            .as_str()
            .unwrap()
            .contains("sample.txt")
    );
    assert_eq!(
        m_get("/api/read_text", serde_json::json!({"path": fa})).as_str(),
        Some("alpha one\nalpha two\ncommon line\n")
    );
    let range_env: serde_json::Value = serde_json::from_str(
        m_get(
            "/api/read_text_range",
            serde_json::json!({"path": fa, "offset": 0, "limit": 9}),
        )
        .as_str()
        .unwrap(),
    )
    .unwrap();
    assert_eq!(range_env["text"].as_str(), Some("alpha one"));
    let fsize_env: serde_json::Value = serde_json::from_str(
        m_get("/api/file_size", serde_json::json!({"path": fa}))
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(fsize_env["size"].as_i64(), Some(32));
    assert_eq!(
        m_get("/api/exists", serde_json::json!({"path": fa})).as_bool(),
        Some(true)
    );
    assert_eq!(
        m_get(
            "/api/exists",
            serde_json::json!({"path": format!("{tmp_s}/missing.txt")})
        )
        .as_bool(),
        Some(false)
    );
    assert_eq!(
        m_get(
            "/api/env_str",
            serde_json::json!({"name": "P984_BACK_PROBE_ENV"})
        )
        .as_str(),
        Some("ok-984")
    );
    assert_eq!(
        m_post(
            "/api/write_text",
            serde_json::json!({"path": cp, "content": "written-984"})
        )
        .as_bool(),
        Some(true)
    );
    assert_eq!(std::fs::read_to_string(&copied).unwrap(), "written-984");
    let rr: serde_json::Value = serde_json::from_str(
        m_post(
            "/api/regex_replace",
            serde_json::json!({"text": "Alpha alpha BETA", "pattern": "alpha", "replacement": "X", "global": true}),
        )
        .as_str()
        .unwrap(),
    )
    .unwrap();
    assert_eq!(rr["count"].as_i64(), Some(2));
    assert_eq!(rr["out"].as_str(), Some("X X BETA"));
    let sf: serde_json::Value = serde_json::from_str(
        m_get(
            "/api/search_files",
            serde_json::json!({"path": da, "pattern": "alpha", "limit": 20}),
        )
        .as_str()
        .unwrap(),
    )
    .unwrap();
    assert_eq!(sf["count"].as_i64(), Some(2));
    let df: serde_json::Value = serde_json::from_str(
        m_get(
            "/api/diff_files",
            serde_json::json!({"path_a": fa, "path_b": fb, "ctx": 3}),
        )
        .as_str()
        .unwrap(),
    )
    .unwrap();
    assert!(df["adds"].as_i64().unwrap_or(0) >= 1 && df["dels"].as_i64().unwrap_or(0) >= 1);
    let dfw: serde_json::Value = serde_json::from_str(
        m_get(
            "/api/diff_files_window",
            serde_json::json!({"path_a": fa, "path_b": fb, "ctx": 3, "rows_offset": 0, "rows_limit": 2}),
        )
        .as_str()
        .unwrap(),
    )
    .unwrap();
    assert!(dfw["rows_total"].as_i64().unwrap_or(0) >= 2);
    assert_eq!(dfw["rows"].as_array().unwrap().len(), 2);
    let dd: serde_json::Value = serde_json::from_str(
        m_get(
            "/api/diff_dirs",
            serde_json::json!({"path_a": da, "path_b": db}),
        )
        .as_str()
        .unwrap(),
    )
    .unwrap();
    assert_eq!(dd["counts"]["modified"].as_i64(), Some(1));
    assert_eq!(
        m_post(
            "/api/sync_delete",
            serde_json::json!({"path": cp, "is_dir": false})
        )
        .as_bool(),
        Some(true)
    );
    assert!(!copied.exists());
    assert_eq!(
        m_post(
            "/api/sync_copy",
            serde_json::json!({"src": fa, "dst": cp, "is_dir": false})
        )
        .as_bool(),
        Some(true)
    );
    assert_eq!(
        std::fs::read_to_string(&copied).unwrap(),
        "alpha one\nalpha two\ncommon line\n"
    );
    let dbuf: serde_json::Value = serde_json::from_str(
        m_get(
            "/api/diff_buffers",
            serde_json::json!({"key_a": "p984-buf-a", "key_b": "p984-buf-b"}),
        )
        .as_str()
        .unwrap(),
    )
    .unwrap();
    assert_eq!(dbuf["adds"].as_i64(), Some(1));
    assert_eq!(dbuf["dels"].as_i64(), Some(1));
    let _ = merged.close();

    // Also verify split loopback HTTP transport on representative GET + POST bool + diff endpoints.
    let proxy = back_proxy::start(BackProxyConfig {
        sessions: vec![spec],
        ..BackProxyConfig::default()
    })
    .expect("start loopback proxy");
    let base = format!("http://127.0.0.1:{}/apps/p984-edit-back", proxy.port);
    let exists_body = ureq::get(&format!("{base}/api/exists"))
        .query("path", &fa)
        .call()
        .expect("split GET /api/exists")
        .into_string()
        .unwrap();
    assert_eq!(
        exists_body.trim(),
        "true",
        "split bool endpoint must return JSON true"
    );
    let write_body = ureq::post(&format!("{base}/api/write_text"))
        .set("content-type", "application/json")
        .send_string(&serde_json::json!({"path": cp, "content": "split-984"}).to_string())
        .expect("split POST /api/write_text")
        .into_string()
        .unwrap();
    assert_eq!(
        write_body.trim(),
        "true",
        "split write_text must return JSON true"
    );
    assert_eq!(std::fs::read_to_string(&copied).unwrap(), "split-984");
    let diff_body = ureq::get(&format!("{base}/api/diff_files_window"))
        .query("path_a", &fa)
        .query("path_b", &fb)
        .query("ctx", "3")
        .query("rows_offset", "0")
        .query("rows_limit", "2")
        .call()
        .expect("split GET /api/diff_files_window")
        .into_string()
        .unwrap();
    let diff_str: String = serde_json::from_str(&diff_body).unwrap();
    let diff_val: serde_json::Value = serde_json::from_str(&diff_str).unwrap();
    assert_eq!(diff_val["rows"].as_array().unwrap().len(), 2);

    drop(proxy);
    let _ = std::fs::remove_dir_all(&tmp);
}

fn count_popovers(view: &View<NodeDesktopMsg>) -> usize {
    match view {
        View::Popover {
            anchor, content, ..
        } => {
            let a = match anchor {
                PopoverAnchor::Widget(v) => count_popovers(v),
                _ => 0,
            };
            1 + a + count_popovers(content)
        }
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::List {
            items: children, ..
        } => children.iter().map(count_popovers).sum(),
        View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::FocusTarget { child, .. }
        | View::Button {
            content: Some(child),
            ..
        }
        | View::MouseArea { content: child, .. } => count_popovers(child),
        _ => 0,
    }
}

fn first_popover_trigger(view: &View<NodeDesktopMsg>) -> Option<(bool, NodeDesktopMsg)> {
    match view {
        View::Popover {
            anchor: PopoverAnchor::Widget(trigger),
            open,
            ..
        } => first_button_msg(trigger).map(|m| (*open, m)),
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::List {
            items: children, ..
        } => children.iter().find_map(first_popover_trigger),
        View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::FocusTarget { child, .. }
        | View::Button {
            content: Some(child),
            ..
        }
        | View::MouseArea { content: child, .. } => first_popover_trigger(child),
        _ => None,
    }
}

fn first_button_msg(view: &View<NodeDesktopMsg>) -> Option<NodeDesktopMsg> {
    match view {
        View::Button { onclick, .. } => Some(onclick.clone()),
        View::Column { children, .. } | View::Row { children, .. } => {
            children.iter().find_map(first_button_msg)
        }
        View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::FocusTarget { child, .. }
        | View::MouseArea { content: child, .. } => first_button_msg(child),
        _ => None,
    }
}

fn view_contains_text(view: &View<NodeDesktopMsg>, needle: &str) -> bool {
    match view {
        View::Text { content, .. } => content.contains(needle),
        View::Button { label, content, .. } => {
            label.contains(needle)
                || content
                    .as_deref()
                    .is_some_and(|c| view_contains_text(c, needle))
        }
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::List {
            items: children, ..
        } => children.iter().any(|c| view_contains_text(c, needle)),
        View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::FocusTarget { child, .. }
        | View::MouseArea { content: child, .. } => view_contains_text(child, needle),
        View::Popover {
            anchor, content, ..
        } => {
            let a = match anchor {
                PopoverAnchor::Widget(v) => view_contains_text(v, needle),
                _ => false,
            };
            a || view_contains_text(content, needle)
        }
        _ => false,
    }
}

fn find_button_by_label(view: &View<NodeDesktopMsg>, needle: &str) -> Option<NodeDesktopMsg> {
    match view {
        View::Button {
            label,
            content,
            onclick,
            ..
        } => {
            if label.contains(needle)
                || content
                    .as_deref()
                    .is_some_and(|c| view_contains_text(c, needle))
            {
                return Some(onclick.clone());
            }
            content
                .as_deref()
                .and_then(|c| find_button_by_label(c, needle))
        }
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::List {
            items: children, ..
        } => children
            .iter()
            .find_map(|c| find_button_by_label(c, needle)),
        View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::FocusTarget { child, .. }
        | View::MouseArea { content: child, .. } => find_button_by_label(child, needle),
        View::Popover {
            anchor, content, ..
        } => {
            if let PopoverAnchor::Widget(v) = anchor {
                if let Some(m) = find_button_by_label(v, needle) {
                    return Some(m);
                }
            }
            find_button_by_label(content, needle)
        }
        _ => None,
    }
}

fn find_tab_close_button(view: &View<NodeDesktopMsg>, title: &str) -> Option<NodeDesktopMsg> {
    match view {
        View::Row { children, .. } => {
            if let Some(found) = children
                .iter()
                .find_map(|c| find_tab_close_button(c, title))
            {
                return Some(found);
            }
            if let Some(pos) = children
                .iter()
                .position(|c| find_button_by_label(c, title).is_some())
            {
                if let Some(close_btn) = children[pos + 1..].iter().find_map(first_button_msg) {
                    return Some(close_btn);
                }
            }
            None
        }
        View::Column { children, .. }
        | View::List {
            items: children, ..
        } => children
            .iter()
            .find_map(|c| find_tab_close_button(c, title)),
        View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::FocusTarget { child, .. }
        | View::MouseArea { content: child, .. } => find_tab_close_button(child, title),
        _ => None,
    }
}

fn materialize_code_editors(view: &View<NodeDesktopMsg>) {
    match view {
        View::CodeEditor {
            key,
            lang,
            line_numbers,
            wrap,
            vi,
            highlight_current_line,
            readonly,
            tab_width,
            font_size,
            ..
        } => {
            ce::ensure_font_system_call();
            let config = ce::CodeEditorConfig {
                lang: lang.clone(),
                line_numbers: *line_numbers,
                wrap: *wrap,
                vi: *vi,
                highlight_current_line: *highlight_current_line,
                readonly: *readonly,
                tab_width: *tab_width as u16,
                font_size: *font_size,
            };
            let sk = ce::storage_key(key);
            let _ = ce::code_editor(&sk, &config);
        }
        View::Column { children, .. }
        | View::Row { children, .. }
        | View::List {
            items: children, ..
        } => {
            for c in children {
                materialize_code_editors(c);
            }
        }
        View::Container { child, .. }
        | View::Scrollable { child, .. }
        | View::FocusTarget { child, .. }
        | View::Button {
            content: Some(child),
            ..
        }
        | View::MouseArea { content: child, .. } => materialize_code_editors(child),
        View::Popover {
            anchor, content, ..
        } => {
            if let PopoverAnchor::Widget(v) = anchor {
                materialize_code_editors(v);
            }
            materialize_code_editors(content);
        }
        _ => {}
    }
}

fn pump(window: &mut AceNodeDesktopWindow) {
    for _ in 0..16 {
        window.on(NodeDesktopMsg::BridgeTick);
        std::thread::sleep(Duration::from_millis(5));
    }
    materialize_code_editors(&window.view());
}

fn wait_tick(window: &mut AceNodeDesktopWindow) {
    materialize_code_editors(&window.view());
    std::thread::sleep(Duration::from_millis(900));
    pump(window);
}

fn press_key(window: &mut AceNodeDesktopWindow, key: &str) {
    let m = window
        .key_message(key)
        .unwrap_or_else(|| panic!("missing shortcut binding for {key}"));
    window.on(m);
    pump(window);
}

fn type_text(key: &str, text: &str) {
    let sk = ce::storage_key(key);
    ce::code_editor_with(&sk, |core| {
        core.set_focused(true);
        ce::with_font_system(|fs| {
            let mut clip = ce::NullClipboard;
            for ch in text.chars() {
                core.handle_input(
                    fs,
                    ce::EditorInput::KeyPressed {
                        key: ce::EditorKey::Char(ch),
                        text: Some(ch.to_string()),
                        modifiers: ce::EditorModifiers::default(),
                    },
                    &mut clip,
                );
            }
        });
    })
    .expect("code editor registered for typing");
}

#[test]
#[ignore = "full standalone auto-edit acceptance (~25s compile in release); run with --release --ignored"]
fn p984_standalone_auto_edit_full_desktop_and_a2vue() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let edit_root = standalone_auto_edit_root().expect("standalone auto-edit checkout required");
    let app_at = edit_root.join("src/front/app.at");

    let ws_root = std::env::temp_dir().join(format!("p984_edit_full_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws_root);
    std::fs::create_dir_all(ws_root.join("src")).unwrap();
    let alpha_path = ws_root.join("src/alpha.txt");
    let beta_path = ws_root.join("src/beta.txt");
    let big_path = ws_root.join("big52mb.txt");
    let fake_appdata = ws_root.join("appdata");
    std::fs::create_dir_all(&fake_appdata).unwrap();
    std::fs::write(&alpha_path, "line1 alpha\nline2 alpha\n").unwrap();
    std::fs::write(&beta_path, "beta one\nbeta two\n").unwrap();

    std::env::set_var("AUTO_PROJECT_DIR", ws_root.to_string_lossy().as_ref());
    std::env::set_var("APPDATA", fake_appdata.to_string_lossy().as_ref());
    std::env::remove_var("AUTO_UI_CHECKED_BACK_SPLIT");

    // 1. Merged boot + LoadWorkspace + APPDATA exists(bool)
    let mut bridge = NodeDesktopBridge::load_app(&app_at, 1, &|s| s.to_string()).expect("load_app");
    let session = bridge.open().expect("bridge.open");
    install_bridge(bridge);
    let mut window = AceNodeDesktopWindow::default();

    let ev = with_bridge(|b| b.evidence()).unwrap();
    assert_eq!(ev["errors"], serde_json::json!([]));
    assert!(field_val(&ev, session, 0, "st_console")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .contains("workspace:"));

    // 2. Shortcuts & Menubar
    let kb = window.key_bindings();
    for key in [
        "Ctrl+n", "Ctrl+o", "Ctrl+s", "Ctrl+z", "Ctrl+y", "Ctrl+f", "Ctrl+h", "Alt+F4",
    ] {
        assert!(kb.contains_key(key), "missing shortcut {key}");
    }
    let view0 = window.view();
    assert!(count_popovers(&view0) >= 3);
    let (open0, trigger) = first_popover_trigger(&view0).expect("menubar popover");
    assert!(!open0);
    window.on(trigger.clone());
    assert!(first_popover_trigger(&window.view()).unwrap().0);
    window.on(trigger);
    assert!(!first_popover_trigger(&window.view()).unwrap().0);

    // 3. Multi-tab open, load, clear, close, switch
    let base_tabs = field_val(&ev, session, 0, "st_tab_count")
        .and_then(|v| v.as_i64())
        .unwrap();
    std::env::set_var("AUTO_OPEN_PATH", alpha_path.to_string_lossy().as_ref());
    press_key(&mut window, "Ctrl+o");
    wait_tick(&mut window);
    let ev = with_bridge(|b| b.evidence()).unwrap();
    assert_eq!(
        field_val(&ev, session, 0, "st_tab_count").and_then(|v| v.as_i64()),
        Some(base_tabs + 1)
    );
    let key_alpha = field_val(&ev, session, 0, "st_active_key")
        .and_then(|v| v.as_str())
        .unwrap()
        .to_string();
    assert_eq!(
        code_editor_text(&key_alpha).unwrap_or_default(),
        "line1 alpha\nline2 alpha\n"
    );

    std::env::set_var("AUTO_OPEN_PATH", beta_path.to_string_lossy().as_ref());
    press_key(&mut window, "Ctrl+o");
    wait_tick(&mut window);
    let ev = with_bridge(|b| b.evidence()).unwrap();
    assert_eq!(
        field_val(&ev, session, 0, "st_tab_count").and_then(|v| v.as_i64()),
        Some(base_tabs + 2)
    );
    press_key(&mut window, "Ctrl+n");
    let ev = with_bridge(|b| b.evidence()).unwrap();
    assert_eq!(
        field_val(&ev, session, 0, "st_title_active").and_then(|v| v.as_str()),
        Some("untitled.at")
    );
    let close_btn =
        find_tab_close_button(&window.view(), "untitled.at").expect("close untitled tab");
    window.on(close_btn);
    pump(&mut window);
    let tab_btn = find_button_by_label(&window.view(), "alpha.txt").expect("alpha tab button");
    window.on(tab_btn);
    pump(&mut window);

    // 4. Real typing + SrcChanged + Undo/Redo
    let on_change_alpha = find_editor_on_change(&window.view(), &key_alpha).expect("on_change");
    type_text(&key_alpha, "EDITED: ");
    window.on(on_change_alpha);
    pump(&mut window);
    assert_eq!(
        code_editor_text(&key_alpha).unwrap_or_default(),
        "EDITED: line1 alpha\nline2 alpha\n"
    );
    press_key(&mut window, "Ctrl+z");
    assert_eq!(
        code_editor_text(&key_alpha).unwrap_or_default(),
        "EDITED:line1 alpha\nline2 alpha\n"
    );
    press_key(&mut window, "Ctrl+y");
    assert_eq!(
        code_editor_text(&key_alpha).unwrap_or_default(),
        "EDITED: line1 alpha\nline2 alpha\n"
    );

    // 5. Dirty close confirmation (Alt+F4 -> Cancel)
    press_key(&mut window, "Alt+F4");
    let ev = with_bridge(|b| b.evidence()).unwrap();
    assert_eq!(
        field_val(&ev, session, 0, "st_quit_confirm_open").and_then(|v| v.as_bool()),
        Some(true)
    );
    window.on(find_button_by_label(&window.view(), "取消").expect("cancel btn"));
    pump(&mut window);
    assert_eq!(
        std::fs::read_to_string(&alpha_path).unwrap(),
        "line1 alpha\nline2 alpha\n"
    );

    // 6. Save (Ctrl+s), close & re-read, and dirty QuitSaveClose
    press_key(&mut window, "Ctrl+s");
    assert_eq!(
        std::fs::read_to_string(&alpha_path).unwrap(),
        "EDITED: line1 alpha\nline2 alpha\n"
    );
    window.on(find_tab_close_button(&window.view(), "alpha.txt").expect("close alpha"));
    pump(&mut window);
    std::env::set_var("AUTO_OPEN_PATH", alpha_path.to_string_lossy().as_ref());
    press_key(&mut window, "Ctrl+o");
    wait_tick(&mut window);
    let ev = with_bridge(|b| b.evidence()).unwrap();
    let key_alpha2 = field_val(&ev, session, 0, "st_active_key")
        .and_then(|v| v.as_str())
        .unwrap()
        .to_string();
    assert_eq!(
        code_editor_text(&key_alpha2).unwrap_or_default(),
        "EDITED: line1 alpha\nline2 alpha\n"
    );
    let on_change_alpha2 = find_editor_on_change(&window.view(), &key_alpha2).expect("on_change2");
    assert!(code_editor_edit(&key_alpha2, 0, 0, "SAVED_ON_QUIT: "));
    window.on(on_change_alpha2);
    pump(&mut window);
    press_key(&mut window, "Alt+F4");
    window.on(find_button_by_label(&window.view(), "保存并退出").expect("save-quit btn"));
    pump(&mut window);
    assert_eq!(
        std::fs::read_to_string(&alpha_path).unwrap(),
        "SAVED_ON_QUIT: EDITED: line1 alpha\nline2 alpha\n"
    );

    // 7. Console toggle + rendering
    press_key(&mut window, "Ctrl+j");
    assert!(
        view_contains_text(&window.view(), "CONSOLE")
            || view_contains_text(&window.view(), "workspace:")
    );

    // 8. 52MB paged-rope big-file gate (PLAN-007/013)
    {
        use std::io::Write;
        let chunk =
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde\n".repeat(16384);
        let mut f = std::fs::File::create(&big_path).unwrap();
        for _ in 0..52 {
            f.write_all(chunk.as_bytes()).unwrap();
        }
    }
    std::env::set_var("AUTO_OPEN_PATH", big_path.to_string_lossy().as_ref());
    press_key(&mut window, "Ctrl+o");
    wait_tick(&mut window);
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        let ev = with_bridge(|b| b.evidence()).unwrap();
        if field_val(&ev, session, 0, "st_load_key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .is_empty()
        {
            break;
        }
        window.on(NodeDesktopMsg::BridgeTick);
        std::thread::sleep(Duration::from_millis(20));
    }
    let ev = with_bridge(|b| b.evidence()).unwrap();
    assert_eq!(
        field_val(&ev, session, 0, "st_lang_active").and_then(|v| v.as_str()),
        Some("plain")
    );
    assert_eq!(
        field_val(&ev, session, 0, "st_loaded_bytes").and_then(|v| v.as_i64()),
        Some(52 * 1024 * 1024)
    );
    let _ = std::fs::remove_file(&big_path);
    let _ = with_bridge(|b| b.close_session());

    // 9. Multi-window (instances = 2) isolation
    let mut bridge2 =
        NodeDesktopBridge::load_app(&app_at, 2, &|s| s.to_string()).expect("mw load_app");
    let sess2 = bridge2.open().expect("mw open");
    install_bridge(bridge2);
    let mut win2 = AceNodeDesktopWindow::default();
    let before = with_bridge(|b| b.evidence()).unwrap();
    let win1_before = field_val(&before, sess2, 1, "st_title_active")
        .and_then(|v| v.as_str())
        .unwrap()
        .to_string();
    press_key(&mut win2, "Ctrl+n");
    let after = with_bridge(|b| b.evidence()).unwrap();
    assert_eq!(
        field_val(&after, sess2, 0, "st_title_active").and_then(|v| v.as_str()),
        Some("untitled.at")
    );
    assert_eq!(
        field_val(&after, sess2, 1, "st_title_active").and_then(|v| v.as_str()),
        Some(win1_before.as_str())
    );
    let _ = with_bridge(|b| b.close_session());

    // 10a. Split loopback HTTP backend open + edit + save
    let proxy = back_proxy::start(BackProxyConfig {
        sessions: vec![SessionSpec {
            app_id: "checked-desktop".into(),
            back_entry: edit_root.join("src/back/api.at"),
        }],
        ..BackProxyConfig::default()
    })
    .expect("start loopback proxy");
    let base = format!("http://127.0.0.1:{}/apps/checked-desktop", proxy.port);
    std::env::set_var("AUTO_UI_CHECKED_BACK_SPLIT", &base);
    let mut sbridge =
        NodeDesktopBridge::load_app(&app_at, 1, &|s| s.to_string()).expect("split load_app");
    let ssess = sbridge.open().expect("split open");
    install_bridge(sbridge);
    let mut swin = AceNodeDesktopWindow::default();
    std::env::set_var("AUTO_OPEN_PATH", beta_path.to_string_lossy().as_ref());
    press_key(&mut swin, "Ctrl+o");
    wait_tick(&mut swin);
    let sev = with_bridge(|b| b.evidence()).unwrap();
    let skey = field_val(&sev, ssess, 0, "st_active_key")
        .and_then(|v| v.as_str())
        .unwrap()
        .to_string();
    assert_eq!(
        code_editor_text(&skey).unwrap_or_default(),
        "beta one\nbeta two\n"
    );
    let on_change_split = find_editor_on_change(&swin.view(), &skey).expect("split on_change");
    assert!(code_editor_edit(&skey, 0, 0, "SPLIT_OK: "));
    swin.on(on_change_split);
    pump(&mut swin);
    press_key(&mut swin, "Ctrl+s");
    assert_eq!(
        std::fs::read_to_string(&beta_path).unwrap(),
        "SPLIT_OK: beta one\nbeta two\n"
    );
    let _ = with_bridge(|b| b.close_session());
    std::env::remove_var("AUTO_UI_CHECKED_BACK_SPLIT");
    drop(proxy);

    // 10b. Vue ACE (A2Vue) deterministic SFC generation
    let app_src = std::fs::read_to_string(&app_at).unwrap();
    let mut modules: Vec<PathBuf> = std::fs::read_dir(app_at.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "at"))
        .filter(|p| p.file_name().is_some_and(|n| n != "app.at"))
        .collect();
    modules.sort();
    let sfc1 = generate_linked_front_sfc(&app_at, &app_src, &modules)
        .expect("A2Vue sfc1")
        .expect("A2Vue linked store");
    let sfc2 = generate_linked_front_sfc(&app_at, &app_src, &modules)
        .expect("A2Vue sfc2")
        .expect("A2Vue linked store 2");
    assert_eq!(sfc1.app, sfc2.app, "A2Vue SFC must be byte-identical");
    for expected in [
        "a2x_str_lit(\"code_editor\")",
        "\"menubar-item\"",
        "a2x_str_lit(\"alert-dialog\")",
        "tag: \"TreeView\"",
        "aceRoutedStoreBinding = [[\"app::editor_store\",\"EditorStore\",",
        "provideRoutedStore",
    ] {
        assert!(
            sfc1.app.contains(expected),
            "A2Vue SFC missing `{expected}`"
        );
    }

    let _ = std::fs::remove_dir_all(&ws_root);
}
