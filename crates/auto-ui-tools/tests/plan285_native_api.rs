//! PLAN-285 (M3.5 Spark A2R): API wait delegation, Route A backend wiring,
//! `native_term` lifecycle & `fs_ext`/`fs_walk` helpers, `checked-a2r`
//! multi-unit refusal, and backend-mutation freshness.
//!
//! Every test runs in-process without spawning `cargo` or `rustc`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use auto_host_runtime::host_runtime::host_capabilities::{
    clear_process_default_terminal_host_provider, set_process_default_terminal_host_provider,
};
use auto_ui_runtime::native_term::{
    engine_free, engine_interrupt, engine_is_exited, engine_resize, engine_rows, engine_spawn,
    engine_write_line, fs_ext, fs_walk, TerminalHostProvider,
};
use auto_ui_tools::a2r_linux_pkg::{
    emit_a2r_linux_crate_with_emitter, LinuxAppEmitter, PackageTarget,
};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .expect("workspace root")
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

struct FakeTermSession {
    cols: i64,
    rows: i64,
    lines: Vec<String>,
    interrupted: bool,
    exited: bool,
}

#[derive(Default)]
struct FakeTerminalProvider {
    next_id: Mutex<i32>,
    sessions: Mutex<HashMap<i64, FakeTermSession>>,
}

impl TerminalHostProvider for FakeTerminalProvider {
    fn spawn(&self, cols: i64, rows: i64) -> i32 {
        let mut next = self.next_id.lock().unwrap();
        *next += 1;
        let id = *next;
        self.sessions.lock().unwrap().insert(
            i64::from(id),
            FakeTermSession {
                cols,
                rows,
                lines: Vec::new(),
                interrupted: false,
                exited: false,
            },
        );
        id
    }
    fn spawn_ex(&self, _p: &str, _a: &[String], _c: &str, cols: i64, rows: i64) -> i32 {
        self.spawn(cols, rows)
    }
    fn write_line(&self, handle: i64, line: &str) {
        if let Some(s) = self.sessions.lock().unwrap().get_mut(&handle) {
            s.lines.push(line.to_string());
        }
    }
    fn write_raw(&self, handle: i64, vt: &str) {
        self.write_line(handle, vt);
    }
    fn rows(&self, handle: i64) -> Vec<String> {
        self.sessions
            .lock()
            .unwrap()
            .get(&handle)
            .map(|s| {
                let mut out = s.lines.clone();
                out.push(format!("{}x{}", s.cols, s.rows));
                out
            })
            .unwrap_or_default()
    }
    fn rows_for(&self, handle: i64, _key: &str) -> Vec<String> {
        self.rows(handle)
    }
    fn resize(&self, handle: i64, cols: i64, rows: i64) {
        if let Some(s) = self.sessions.lock().unwrap().get_mut(&handle) {
            s.cols = cols;
            s.rows = rows;
        }
    }
    fn apply_resize(&self, _handle: i64) -> i32 { 0 }
    fn apply_resize_for(&self, _handle: i64, _key: &str) -> i32 { 0 }
    fn pump_input(&self, _handle: i64) -> i32 { 0 }
    fn pump_for(&self, _handle: i64, _key: &str) -> i32 { 0 }
    fn scroll_pending_for(&self, _handle: i64, _key: &str) -> i32 { 0 }
    fn pend_resize_geom(&self, _key: &str, _geom: &str) -> i32 { 0 }
    fn menu_take(&self) -> i32 { -1 }
    fn interrupt(&self, handle: i64) -> i32 {
        if let Some(s) = self.sessions.lock().unwrap().get_mut(&handle) {
            s.interrupted = true;
            0
        } else {
            -1
        }
    }
    fn is_exited(&self, handle: i64) -> bool {
        self.sessions
            .lock()
            .unwrap()
            .get(&handle)
            .map(|s| s.exited)
            .unwrap_or(true)
    }
    fn free(&self, handle: i64) {
        self.sessions.lock().unwrap().remove(&handle);
    }
    fn cursor_row(&self, _handle: i64) -> i32 { 0 }
    fn cursor_col(&self, _handle: i64) -> i32 { 0 }
    fn viewport_cols(&self, handle: i64) -> i32 {
        self.sessions.lock().unwrap().get(&handle).map(|s| s.cols as i32).unwrap_or(0)
    }
    fn viewport_rows(&self, handle: i64) -> i32 {
        self.sessions.lock().unwrap().get(&handle).map(|s| s.rows as i32).unwrap_or(0)
    }
    fn backlog_pending_mb(&self, _handle: i64) -> i32 { 0 }
    fn backlog_paused(&self, _handle: i64) -> i32 { 0 }
    fn backlog_take_alerts(&self, _handle: i64) -> i32 { 0 }
    fn backlog_dropped(&self, _handle: i64) -> i32 { 0 }
    fn history(&self, _handle: i64) -> i32 { 0 }
    fn window_width(&self) -> i32 { 0 }
    fn window_height(&self) -> i32 { 0 }
    fn config_profiles(&self) -> Vec<String> { Vec::new() }
    fn config_default_profile(&self) -> String { String::new() }
    fn config_profiles_full(&self) -> Vec<String> { Vec::new() }
    fn config_spawn_program(&self, _profile: &str) -> String { String::new() }
    fn config_spawn_argv(&self, _profile: &str) -> Vec<String> { Vec::new() }
    fn config_spawn_cwd(&self, _profile: &str) -> String { String::new() }
}

struct ProviderGuard;
impl Drop for ProviderGuard {
    fn drop(&mut self) {
        clear_process_default_terminal_host_provider();
    }
}

#[test]
fn v02_native_term_lifecycle_and_invalid_handle_rejection() {
    // Without an external `libautoterm_engine.so` or registered provider, spawn fails closed with 0.
    clear_process_default_terminal_host_provider();
    assert_eq!(
        engine_spawn(80, 24),
        0,
        "engine_spawn must fail closed with 0 when no terminal engine library or provider is installed"
    );

    // Invalid handles must be rejected cleanly without panicking.
    assert!(!engine_write_line(-1, "echo hi"));
    assert!(!engine_resize(-1, 80, 24));
    assert_eq!(engine_interrupt(-1), -1);
    assert!(engine_rows(-1).is_empty());
    assert!(engine_is_exited(-1));
    assert!(!engine_free(-1));

    assert!(!engine_write_line(999_999, "echo hi"));
    assert!(!engine_resize(999_999, 80, 24));
    assert_eq!(engine_interrupt(999_999), -1);
    assert!(engine_rows(999_999).is_empty());
    assert!(engine_is_exited(999_999));
    assert!(!engine_free(999_999));

    // Register a real in-process TerminalHostProvider and verify the full lifecycle.
    let provider = Arc::new(FakeTerminalProvider::default());
    set_process_default_terminal_host_provider(provider);
    let _guard = ProviderGuard;

    let handle = engine_spawn(80, 24);
    assert!(handle > 0, "engine_spawn must return a positive handle with an active provider");
    assert!(!engine_is_exited(handle));
    assert!(engine_write_line(handle, "echo ui285"));
    assert!(engine_resize(handle, 100, 30));
    let rows = engine_rows(handle);
    assert!(rows.iter().any(|r| r == "echo ui285"), "rows must include written line: {rows:?}");
    assert!(rows.iter().any(|r| r == "100x30"), "rows must reflect resize: {rows:?}");
    assert_eq!(engine_interrupt(handle), 0);
    assert!(engine_free(handle));
    // Double free and post-free operations must fail closed.
    assert!(!engine_free(handle));
    assert!(!engine_write_line(handle, "echo after-free"));
    assert!(!engine_resize(handle, 80, 24));
    assert_eq!(engine_interrupt(handle), -1);
    assert!(engine_rows(handle).is_empty());
    assert!(engine_is_exited(handle));
}

#[test]
fn v02_fs_ext_and_fs_walk_skip_symlinks() {
    assert_eq!(fs_ext("/tmp/archive.tar.gz"), "gz");
    assert_eq!(fs_ext("/tmp/readme.md"), "md");
    assert_eq!(fs_ext("/tmp/noext"), "");

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("root");
    let nested = root.join("sub");
    fs::create_dir_all(&nested).unwrap();
    let f1 = root.join("a.txt");
    let f2 = nested.join("b.rs");
    fs::write(&f1, "alpha").unwrap();
    fs::write(&f2, "beta").unwrap();

    let outside = tmp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "nope").unwrap();

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, root.join("sym_dir")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("sym_file")).unwrap();
    }

    let walked_json = fs_walk(&root.to_string_lossy());
    let walked: Vec<String> = serde_json::from_str(&walked_json).unwrap();
    assert!(walked.iter().any(|p| p.ends_with("a.txt")));
    assert!(walked.iter().any(|p| p.ends_with("b.rs")));
    #[cfg(unix)]
    {
        assert!(
            !walked
                .iter()
                .any(|p| p.contains("sym_dir") || p.contains("sym_file")),
            "fs_walk must skip symlinks, got: {walked:?}"
        );
        assert!(
            !walked.iter().any(|p| p.contains("secret.txt")),
            "fs_walk must not traverse symlinked directories, got: {walked:?}"
        );
    }
    assert_eq!(fs_walk(&tmp.path().join("missing").to_string_lossy()), "[]");
}

#[test]
fn v02_route_a_explorer_shape_and_awaited_api_contract() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("explorer_shape");

    write_file(
        &proj.join("pac.at"),
        r#"
name = "explorer-shape"
version = "0.1.0"
"#,
    );
    write_file(
        &proj.join("src/back/downloads.at"),
        r#"
pub type DlTask = {
    id: str
    state: str
}

pub fn make_label(prefix str, task_id str) str {
    return prefix + ":" + task_id
}
"#,
    );
    write_file(
        &proj.join("src/back/api.at"),
        r#"
use downloads

pub type Reply = {
    ok: bool
    label: str
    code: int
}

#[api(method = "GET", path = "/probe")]
pub fn probe_item(name str, count int) Reply {
    let lbl str = make_label(name, "ok")
    return Reply { ok: true, label: lbl, code: count }
}
"#,
    );
    write_file(
        &proj.join("src/front/app.at"),
        r#"
use back.api: probe_item, Reply

fn local_helper(x int) int {
    return x + 1
}

widget App {
    model {
        var out str = ""
        var calls int = 0
        var last_code int = 0
    }
    msg {
        RunProbe
    }
    view {
        col {
            text .out
        }
    }
    on {
        .RunProbe -> {
            let r1 = probe_item("中文", 17).wait
            let r2 = probe_item("次序", 29).wait
            if r1.ok && r2.ok {
                .out = r1.label + "|" + r2.label
                .last_code = r2.code
            } else {
                .out = "err"
            }
            .calls = local_helper(.calls)
        }
    }
}
"#,
    );

    let out = tmp.path().join("out");
    let (_rec, emitter) = emit_a2r_linux_crate_with_emitter(
        &proj,
        "explorer-shape",
        &out,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
        LinuxAppEmitter::RustUi,
    )
    .expect("emit explorer-shape must succeed");
    assert_eq!(emitter, LinuxAppEmitter::RustUi);

    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();
    assert!(
        !main_rs.contains("route A inactive"),
        "Route A must be active for explorer-shape"
    );
    assert!(
        main_rs.contains("fn __auto_wait_probe_item(")
            && main_rs.contains("api_impl::probe_item("),
        "emitted main.rs must emit __auto_wait_probe_item delegating to api_impl::probe_item"
    );
    assert!(
        main_rs.contains("local_helper("),
        "non-API helper must stay as a local call"
    );
    let def_count = main_rs.matches("fn __auto_wait_probe_item(").count();
    let call_count = main_rs.matches("__auto_wait_probe_item(").count() - def_count;
    assert_eq!(
        call_count, 2,
        "two sequential awaits must emit exactly two backend call sites (got {call_count}, defs={def_count})"
    );
    assert!(
        main_rs.contains("\"中文\"") && main_rs.contains("\"次序\""),
        "Chinese text arguments must be preserved verbatim"
    );
}

#[test]
fn v02_route_a_config_shape_wires_native_term_and_records() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("config_shape");

    write_file(
        &proj.join("pac.at"),
        r#"
name = "config-shape"
version = "0.1.0"
"#,
    );
    write_file(
        &proj.join("src/back/api.at"),
        r#"
pub type SysInfo = {
    ok: bool
    hostname: str
}

#[api(method = "GET", path = "/sysinfo")]
pub fn system_info() SysInfo {
    return SysInfo {
        ok: true,
        hostname: "spark-node",
    }
}

#[api(method = "POST", path = "/term/spawn")]
pub fn termSpawn(cols int, rows int) int {
    return Term.engine_spawn(cols, rows)
}
"#,
    );
    write_file(
        &proj.join("src/front/app.at"),
        r#"
use back.api: system_info, termSpawn, SysInfo

widget App {
    model {
        var host str = ""
        var tid int = 0
    }
    msg {
        Boot
    }
    view {
        col {
            text .host
        }
    }
    on {
        .Boot -> {
            let info = system_info().wait
            if info.ok {
                .host = info.hostname
            }
            .tid = termSpawn(80, 24).wait
        }
    }
}
"#,
    );

    let out = tmp.path().join("out");
    let (_rec, _emitter) = emit_a2r_linux_crate_with_emitter(
        &proj,
        "config-shape",
        &out,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
        LinuxAppEmitter::RustUi,
    )
    .expect("emit config-shape must succeed");

    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();
    assert!(
        !main_rs.contains("route A inactive"),
        "Route A must be active for config-shape"
    );
    assert!(
        main_rs.contains("auto_ui_runtime::native_term"),
        "emitted main.rs must wire Term.engine_* to auto_ui_runtime::native_term"
    );
    assert!(
        main_rs.contains("fn __auto_wait_system_info(")
            && main_rs.contains("fn __auto_wait_termSpawn("),
        "emitted main.rs must emit wait wrappers for system_info and termSpawn"
    );
    assert!(
        main_rs.contains("Term::engine_spawn("),
        "emitted main.rs must rewrite Term.engine_spawn to Term::engine_spawn"
    );
}

#[test]
fn v01_checked_a2r_refuses_multi_unit_and_freshness_tracks_backend_mutation() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("freshness_proj");

    write_file(
        &proj.join("pac.at"),
        r#"
name = "freshness"
version = "0.1.0"
"#,
    );
    write_file(
        &proj.join("src/back/api.at"),
        r#"
#[api(method = "GET", path = "/greet")]
pub fn greet() str {
    return "alpha"
}
"#,
    );
    write_file(
        &proj.join("src/front/app.at"),
        r#"
use back.api: greet

widget App {
    model { var msg str = "" }
    msg { Load }
    view { text .msg }
    on {
        .Load -> {
            .msg = greet().wait
        }
    }
}
"#,
    );

    // Explicit checked-a2r must refuse multi-unit/unsupported apps without silent RustUi fallback.
    let checked_out = tmp.path().join("checked-out");
    let err = emit_a2r_linux_crate_with_emitter(
        &proj,
        "freshness",
        &checked_out,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
        LinuxAppEmitter::CheckedA2r,
    )
    .expect_err("checked-a2r must refuse unsupported app without RustUi fallback");
    assert!(
        err.contains("source.") || err.contains("a2r.emit") || err.contains("unsupported"),
        "unexpected checked-a2r diagnostic: {err}"
    );

    // Backend-mutation freshness: mutating src/back/api.at must update generated code and hash.
    let out1 = tmp.path().join("out1");
    let (rec1, _) = emit_a2r_linux_crate_with_emitter(
        &proj,
        "freshness",
        &out1,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
        LinuxAppEmitter::RustUi,
    )
    .unwrap();
    let main1 = fs::read_to_string(out1.join("src/main.rs")).unwrap();
    assert!(main1.contains("\"alpha\""), "expected alpha in out1");
    assert!(!main1.contains("\"beta\""), "unexpected beta in out1");

    write_file(
        &proj.join("src/back/api.at"),
        r#"
#[api(method = "GET", path = "/greet")]
pub fn greet() str {
    return "beta"
}
"#,
    );
    let out2 = tmp.path().join("out2");
    let (rec2, _) = emit_a2r_linux_crate_with_emitter(
        &proj,
        "freshness",
        &out2,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
        LinuxAppEmitter::RustUi,
    )
    .unwrap();
    let main2 = fs::read_to_string(out2.join("src/main.rs")).unwrap();
    assert!(main2.contains("\"beta\""), "expected beta in out2");
    assert!(!main2.contains("\"alpha\""), "unexpected alpha in out2");
    assert_ne!(
        rec1.source_sha256, rec2.source_sha256,
        "source_sha256 must change when src/back/api.at changes"
    );
    assert_ne!(
        rec1.a2r_lib_rs_sha256, rec2.a2r_lib_rs_sha256,
        "a2r_lib_rs_sha256 must change when src/back/api.at changes"
    );
}
