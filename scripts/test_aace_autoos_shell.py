"""Compile and verify all 5 unmodified auto-os/shell/*.at desktop faces across
AAV, AAC Release, and AA2R Release — including projection protocol parity,
__desktop_cmd bus verification, 4-edge taskbar views, and live X11 Iced rendering."""
import argparse
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request

UI_SCRIPTS = Path(__file__).resolve().parent
LANG_SCRIPTS = UI_SCRIPTS.parents[1] / "auto-lang/scripts"
for p in (UI_SCRIPTS, LANG_SCRIPTS):
    if str(p) not in sys.path:
        sys.path.insert(0, str(p))

import aace_link
from aace_app_package import resolve_app
from aace_store_compile import compile_store, emit_store

FACES = [
    ("shell", "shell.at"),
    ("desktop", "desktop.at"),
    ("dashboard", "dashboard.at"),
    ("notification_center", "notification_center.at"),
    ("switcher", "switcher.at"),
]

FACE_PROBES = {
    "shell": r'''
pub fn inject_sample_projection(app: &mut App) {
    app.model["__dock_enabled"] = serde_json::json!("1");
    app.model["__dock_position"] = serde_json::json!("bottom");
    app.model["__dock_root_align"] = serde_json::json!("justify-end");
    app.model["__dock_border"] = serde_json::json!("border-t border-white/10");
    app.model["__dock_pop_start"] = serde_json::json!("top-start");
    app.model["__dock_pop_end"] = serde_json::json!("top-end");
    app.model["__wm_clock"] = serde_json::json!("12:30");
    app.model["__wm_date"] = serde_json::json!("1月1日 周五");
    app.model["__wm_notes_badge"] = serde_json::json!("3");
    app.model["__wm_running"] = serde_json::json!(",auto-calc,auto-jade,");
    app.model["__wm_focused_app"] = serde_json::json!("auto-calc");
    app.model["__wm_layout"] = serde_json::json!("free");
    app.model["__wm_workspaces"] = serde_json::json!([
        {"id": "ws-1", "name": "工作", "label": "1", "current": "1", "more": ""},
        {"id": "ws-2", "name": "开发", "label": "2", "current": "", "more": ""}
    ]);
    app.model["__wm_wins"] = serde_json::json!([
        {"wid": "w1", "title": "AutoCalc", "app": "auto-calc", "icon": "calculator", "workspace": "ws-1", "focused": "1", "native": "", "pager": "1"},
        {"wid": "w2", "title": "AutoJade", "app": "auto-jade", "icon": "file-text", "workspace": "ws-1", "focused": "", "native": "", "pager": "1"}
    ]);
    app.model["__dock_pinned"] = serde_json::json!([
        {"id": "auto-jade", "icon": "file-text", "running": "1"}
    ]);
    app.model["__dock_pinned_csv"] = serde_json::json!(",auto-jade,");
}

pub fn verify_face() {
    let mut app = App::new();
    inject_sample_projection(&mut app);

    // Command bus verification
    app.on(AppMsg::SummonLauncher);
    assert_eq!(app.model["__desktop_cmd"].as_str(), Some("summon\tlauncher"));

    app.on(AppMsg::WorkspaceMenu);
    assert_eq!(app.model["workspace_open"].as_str(), Some("1"));
    app.on(AppMsg::SetWorkspace("ws-2".to_owned()));
    assert_eq!(app.model["workspace_open"].as_str(), Some(""));
    assert_eq!(app.model["__desktop_cmd"].as_str(), Some("summon\tlauncher\nchrome_open\nchrome_close\nworkspace\tws-2"));

    app.on(AppMsg::LayoutGrid);
    app.on(AppMsg::NotificationToggle);
    app.on(AppMsg::DashboardToggle);
    app.on(AppMsg::OpenSettingsPanel);
    app.on(AppMsg::ShutdownRequest);
    assert_eq!(app.model["shutdown_ask"].as_str(), Some("1"));
    app.on(AppMsg::ShutdownCancel);
    assert_eq!(app.model["shutdown_ask"].as_str(), Some(""));
    app.on(AppMsg::ShutdownRequest);
    app.on(AppMsg::ShutdownConfirm);
    assert_eq!(app.model["shutdown_ask"].as_str(), Some(""));
    let cmds = app.model["__desktop_cmd"].as_str().unwrap();
    assert_eq!(
        cmds,
        "summon\tlauncher\nchrome_open\nchrome_close\nworkspace\tws-2\nlayout_toggle\tgrid\nnotes_toggle\ndashboard_toggle\nopen_settings\nchrome_open\nchrome_close\nchrome_open\nchrome_close\nshutdown"
    );

    // Verify all 4 taskbar edges build valid native View trees
    for (pos, align) in [
        ("bottom", "justify-end"),
        ("top", "justify-start"),
        ("left", "items-start"),
        ("right", "items-end"),
    ] {
        app.model["__dock_position"] = serde_json::json!(pos);
        app.model["__dock_root_align"] = serde_json::json!(align);
        let v = Component::view(&app);
        assert!(!matches!(v, View::Empty), "empty view for edge {pos}");
    }
    println!("PASS shell Desktop bus=7cmds edges=4");
}
''',
    "desktop": r'''
pub fn inject_sample_projection(app: &mut App) {
    app.model["__desktop_bg"] = serde_json::json!("bg-[#141d2b]");
    app.model["__desktop_label_dark"] = serde_json::json!("1");
    app.model["__desktop_icons"] = serde_json::json!([
        {"id": "auto-calc", "icon": "calculator", "label": "计算器", "src": "pinned", "color": "#3b82f6", "full": "0"},
        {"id": "auto-jade", "icon": "file-text", "label": "AutoJade", "src": "pinned", "color": "#10b981", "full": "0"},
        {"id": "auto-calendar", "icon": "calendar", "label": "日历", "src": "pinned", "color": "#8b5cf6", "full": "0"}
    ]);
    app.model["__desktop_cells"] = serde_json::json!([
        {"id": "auto-calc", "icon": "calculator", "label": "计算器", "color": "#3b82f6", "full": "0", "c": "0", "r": "0", "empty": "0"},
        {"id": "auto-jade", "icon": "file-text", "label": "AutoJade", "color": "#10b981", "full": "0", "c": "0", "r": "1", "empty": "0"},
        {"id": "auto-calendar", "icon": "calendar", "label": "日历", "color": "#8b5cf6", "full": "0", "c": "0", "r": "2", "empty": "0"}
    ]);
    app.model["__desktop_cell_ids"] = serde_json::json!(["auto-calc", "auto-jade", "auto-calendar"]);
    app.model["__desktop_cell_cs"] = serde_json::json!(["0", "0", "0"]);
    app.model["__desktop_cell_rs"] = serde_json::json!(["0", "1", "2"]);
}

pub fn verify_face() {
    let mut app = App::new();
    inject_sample_projection(&mut app);

    app.on(AppMsg::ActivateApp("auto-calc".to_owned()));
    assert_eq!(app.model["__desktop_cmd"].as_str(), Some("activate\tauto-calc"));
    app.on(AppMsg::BlankMenu);
    assert!(!app.model["blank_menu"].as_str().unwrap_or("").is_empty());
    app.on(AppMsg::ToggleDashboardBlank);
    assert_eq!(app.model["blank_menu"].as_str(), Some(""));
    app.on(AppMsg::ResetIconsBlank);
    app.on(AppMsg::ThemeAutoDark);
    let cmds = app.model["__desktop_cmd"].as_str().unwrap();
    assert_eq!(
        cmds,
        "activate\tauto-calc\ndashboard_toggle\ndesktop_icons_reset\nset_theme_policy\tAuto\tdark"
    );
    let v = Component::view(&app);
    assert!(!matches!(v, View::Empty));
    println!("PASS desktop DesktopSurface bus=4cmds icons=3");
}
''',
    "dashboard": r'''
pub fn inject_sample_projection(app: &mut App) {
    app.model["visible"] = serde_json::json!("1");
    app.model["hosted"] = serde_json::json!("1");
    app.model["face_ids"] = serde_json::json!(["clock", "calendar"]);
    app.model["face_titles"] = serde_json::json!(["时钟", "日历"]);
    app.model["face_icons"] = serde_json::json!(["clock", "calendar"]);
    app.model["face_statuses"] = serde_json::json!(["running", "running"]);
    app.model["face_spans"] = serde_json::json!(["1", "1"]);
    app.model["face_tabs"] = serde_json::json!(["main", "system"]);
}

pub fn verify_face() {
    let mut app = App::new();
    inject_sample_projection(&mut app);
    app.on(AppMsg::RebuildFaces);
    assert_eq!(app.model["nrows"].as_i64(), Some(2));
    app.on(AppMsg::SelectTab("system".to_owned()));
    assert_eq!(app.model["active_tab"].as_str(), Some("system"));
    app.on(AppMsg::ShowClose);
    assert_eq!(app.model["show_close"].as_str(), Some("1"));
    let v = Component::view(&app);
    assert!(!matches!(v, View::Empty));
    app.on(AppMsg::Close);
    assert_eq!(app.model["visible"].as_str(), Some("0"));
    assert_eq!(app.model["__dashboard_cmd"].as_str(), Some("dashboard_close\n"));
    println!("PASS dashboard DashboardPanel nrows=2 tab=system close=ok");
}
''',
    "notification_center": r'''
pub fn inject_sample_projection(app: &mut App) {
    app.model["visible"] = serde_json::json!("1");
    app.model["hosted"] = serde_json::json!("1");
    app.model["note_ids"] = serde_json::json!(["n1", "n2"]);
    app.model["note_kinds"] = serde_json::json!(["info", "success"]);
    app.model["note_msgs"] = serde_json::json!(["构建完成", "日历同步成功"]);
    app.model["note_ats"] = serde_json::json!(["12:00", "12:05"]);
    app.model["note_apps"] = serde_json::json!(["auto-jade", "auto-calendar"]);
}

pub fn verify_face() {
    let mut app = App::new();
    inject_sample_projection(&mut app);
    app.on(AppMsg::RebuildNotes);
    assert_eq!(app.model["nrows"].as_i64(), Some(2));
    let v = Component::view(&app);
    assert!(!matches!(v, View::Empty));
    app.on(AppMsg::Dismiss("n1".to_owned()));
    app.on(AppMsg::ClearAll);
    let cmds = app.model["__desktop_cmd"].as_str().unwrap();
    assert!(cmds.contains("notes_dismiss\tn1"), "missing dismiss in {cmds:?}");
    assert!(cmds.contains("notes_clear"), "missing clear in {cmds:?}");
    println!("PASS notification_center NotificationCenter nrows=2 dismiss+clear=ok");
}
''',
    "switcher": r'''
pub fn inject_sample_projection(app: &mut App) {
    app.model["visible"] = serde_json::json!("1");
    app.model["hosted"] = serde_json::json!("1");
    app.model["mru_wids"] = serde_json::json!(["w1", "w2"]);
    app.model["mru_titles"] = serde_json::json!(["AutoCalc", "AutoJade"]);
    app.model["mru_icons"] = serde_json::json!(["calculator", "file-text"]);
    app.model["mru_thumbs"] = serde_json::json!(["1", "1"]);
}

pub fn verify_face() {
    let mut app = App::new();
    inject_sample_projection(&mut app);
    app.on(AppMsg::RebuildMru);
    assert_eq!(app.model["nres"].as_i64(), Some(2));
    assert_eq!(app.model["sel"].as_i64(), Some(1));
    let v = Component::view(&app);
    assert!(!matches!(v, View::Empty));
    app.on(AppMsg::Advance);
    assert_eq!(app.model["sel"].as_i64(), Some(0));
    app.on(AppMsg::Advance);
    assert_eq!(app.model["sel"].as_i64(), Some(1));
    app.on(AppMsg::Pick);
    assert_eq!(app.model["visible"].as_str(), Some("0"));
    assert_eq!(app.model["__desktop_cmd"].as_str(), Some("focus\tw2"));
    println!("PASS switcher Switcher nres=2 advance+pick=focus\\tw2");
}
''',
}

BIN_MAIN_TEMPLATE = r'''#![allow(dead_code, unused_imports)]
#[path = "__APP_RS__"]
mod app;
#[path = "../palette.rs"]
mod palette;

use auto_ui_runtime::ui::{Component, View};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

fn mem_store() -> &'static Mutex<HashMap<String, String>> {
    static S: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}
pub fn storage_get(k: &str) -> String {
    mem_store().lock().unwrap().get(k).cloned().unwrap_or_default()
}
pub fn storage_set(k: &str, v: &str) {
    mem_store().lock().unwrap().insert(k.to_owned(), v.to_owned());
}
pub fn clipboard_get() -> String { String::new() }
pub fn clipboard_set(_v: &str) {}
pub fn tracing() -> bool { false }
pub fn record_event<M, A>(_e: &M, _a: &A) {}
pub fn calculation_limit<A>(_a: &A) { panic!("unexpected calculation_limit"); }
pub fn display_text<M: Clone + std::fmt::Debug>(text: String, style: &str) -> View<M> {
    View::text_styled(text, style)
}

#[derive(Clone, Debug)]
struct LiveShell(app::App);
impl Default for LiveShell {
    fn default() -> Self {
        let mut a = app::App::new();
        app::inject_sample_projection(&mut a);
        Self(a)
    }
}
impl Component for LiveShell {
    type Msg = app::AppMsg;
    fn on(&mut self, msg: Self::Msg) {
        self.0.on(msg);
    }
    fn view(&self) -> View<Self::Msg> {
        self.0.view()
    }
    fn dispatch_named(&mut self, name: &str, arg: Option<&str>) -> bool {
        self.0.dispatch_named(name, arg)
    }
    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> {
        self.0.state_snapshot()
    }
}

fn main() {
    if std::env::args().any(|a| a == "--live-x11") {
        auto_ui_runtime::ui::iced::run_app_with_title::<LiveShell>(Some(app::TITLE))
            .expect("live X11 shell run");
        return;
    }
    app::verify_face();
}
'''


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def mcp_call(port: int, tool: str, arguments=None, timeout=10.0):
    payload = json.dumps({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "autoui_" + tool, "arguments": arguments or {}},
    }).encode("utf-8")
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/mcp",
        data=payload,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        reply = json.loads(resp.read().decode("utf-8"))
    if "error" in reply:
        raise RuntimeError(f"MCP error on {tool}: {reply['error']}")
    res = reply["result"]
    text = res["content"][0]["text"]
    if res.get("isError"):
        raise RuntimeError(f"MCP tool {tool} failed: {text}")
    return text


def run_live_x11_face(exe: Path, face: str, backend: str, shot_dir: Path):
    import re
    port = free_port()
    run_cwd = shot_dir / f"{face}_{backend}_run"
    if run_cwd.exists():
        shutil.rmtree(run_cwd)
    run_cwd.mkdir(parents=True)

    env = dict(os.environ)
    env.setdefault("DISPLAY", ":1")
    env.setdefault("VK_ICD_FILENAMES", "/usr/share/vulkan/icd.d/lvp_icd.json")
    env["AUTOUI_MCP_PORT"] = str(port)
    env["AUTO_VM_WINDOW"] = "1280x720"

    proc = subprocess.Popen(
        [str(exe), "--live-x11"],
        cwd=run_cwd,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        t0 = time.monotonic()
        tree_text = None
        while time.monotonic() - t0 < 15.0:
            if proc.poll() is not None:
                out, err = proc.communicate(timeout=2)
                raise RuntimeError(f"live X11 {face} [{backend}] exited early rc={proc.returncode}: {err}")
            try:
                tree_text = mcp_call(port, "snapshot", {"mode": "rendered"}, timeout=2.0)
                if tree_text and "vnode_" in tree_text:
                    break
            except Exception:
                time.sleep(0.12)
        if not tree_text or "vnode_" not in tree_text:
            raise RuntimeError(f"live X11 {face} [{backend}] MCP timed out")
        ready_ms = int((time.monotonic() - t0) * 1000)

        # Capture real PNG screenshot before clicking
        shot_name = f"{face}_{backend}"
        mcp_call(port, "screenshot", {"name": shot_name, "baseline": True})
        src_png = run_cwd / "tests/screenshots" / f"{shot_name}.png"
        dst_png = shot_dir / f"{shot_name}.png"
        shutil.copy2(src_png, dst_png)
        raw_png = dst_png.read_bytes()
        assert raw_png.startswith(b"\x89PNG\r\n\x1a\n") and len(raw_png) > 1024, f"invalid PNG for {face} [{backend}]"

        # Interactive live clicks via MCP on real rendered buttons in shell taskbar:
        # button[0] = Launcher (SummonLauncher), button[1] = Virtual Desktop switcher (WorkspaceMenu)
        if face == "shell":
            btns = re.findall(r'button\s+#(vnode_\d+)', tree_text)
            assert len(btns) >= 2, f"expected >=2 taskbar buttons in shell AURA tree:\n{tree_text[:1200]}"
            mcp_call(port, "action", {"element_id": btns[0], "action": "press"})
            time.sleep(0.15)
            st = mcp_call(port, "state", {"fields": ["__desktop_cmd"]})
            assert "summon" in st and "launcher" in st, f"SummonLauncher click state mismatch: {st}"
            mcp_call(port, "action", {"element_id": btns[1], "action": "press"})
            time.sleep(0.15)
            st2 = mcp_call(port, "state", {"fields": ["workspace_open", "__desktop_cmd"]})
            assert "workspace_open: \"1\"" in st2 and "chrome_open" in st2, f"WorkspaceMenu click state mismatch: {st2}"

        print(f"  LIVE X11 {face:8s} [{backend.upper():4s}] ready={ready_ms:4d}ms aura={len(tree_text):5d}B shot={len(raw_png)}B", flush=True)
        return tree_text, len(raw_png)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=2)


def build_and_verify_backend(shell_dir: Path, backend: str, frontend: Path, sdk: Path, vm_src: Path, target: Path, out: Path, live_x11: bool):
    bdir = out / backend
    host = aace_link.UI.parent / "auto-lang/crates/auto-host-runtime"
    native_std = aace_link.UI.parent / "auto-lang/crates/auto-native-std"

    live_trees = {}
    shot_dir = out / "shots"
    shot_dir.mkdir(parents=True, exist_ok=True)
    print(f"=== auto-os shell pack [{backend.upper()}] ===", flush=True)

    for face, fname in FACES:
        at = shell_dir / fname
        pkg = resolve_app(at)
        themes_path = Path(pkg["themes"]["path"])
        cdir = bdir / "compile" / face
        if cdir.exists():
            shutil.rmtree(cdir)
        runtime_rs, obj_path = compile_store(pkg, frontend, cdir, backend, sdk, vm_src, 4)
        src_text = at.read_text(encoding="utf-8")
        component, _ = emit_store(src_text, pkg)

        proj = bdir / "projects" / face
        if proj.exists():
            shutil.rmtree(proj)
        (proj / "src").mkdir(parents=True)

        app_rs_content = (
            runtime_rs
            + "\n#[allow(unused_imports)]\nuse crate::{storage_get, storage_set, clipboard_get, clipboard_set};\n"
            + f'pub const PACKAGE_ID: &str = "auto-os-{face}";\n'
            + f'pub const TITLE: &str = "AutoOS {face} [{backend.upper()}]";\n'
            + 'pub const VERSION: &str = "0.1.0";\n'
            + 'pub const WINDOW: &str = "";\n'
            + component
            + "\n"
            + FACE_PROBES[face]
        )
        (proj / "src/app.rs").write_text(app_rs_content, encoding="utf-8")
        (proj / "src/main.rs").write_text(
            BIN_MAIN_TEMPLATE.replace('#[path = "__APP_RS__"]\nmod app;\n#[path = "../palette.rs"]\nmod palette;', "mod app;\nmod palette;"),
            encoding="utf-8",
        )

        crate_name = f"autoos-{face}-{backend}"
        manifest = aace_link.manifest(crate_name, retained_grid=True) + f'''
[dependencies.auto-host-runtime]
path = "{host.as_posix()}"

[dependencies.auto-native-std]
path = "{native_std.as_posix()}"

[dependencies.tempfile]
version = "3"
'''
        (proj / "Cargo.toml").write_text(manifest, encoding="utf-8")

        steps = [
            'fn main() {',
            '    if cfg!(target_os = "linux") {',
            '        println!("cargo:rustc-link-arg=-Wl,-z,stack-size=67108864");',
            '    }',
        ]
        if obj_path is not None:
            obj = Path(obj_path).resolve(strict=True)
            stem = obj.stem.removeprefix("lib")
            steps.append(f'    println!("cargo:rustc-link-search=native={obj.parent.as_posix()}");')
            steps.append(f'    println!("cargo:rustc-link-lib=static={stem}");')
        (proj / "build.rs").write_text("\n".join(steps + ["}", ""]), encoding="utf-8")
        shutil.copyfile(aace_link.UI / "Cargo.lock", proj / "Cargo.lock")
        shutil.copyfile(aace_link.TEMPLATES / "palette.rs", proj / "src/palette.rs")
        aace_link._palettes(proj, themes_path, target, True)

        exe = aace_link._build(proj, crate_name, target, True, proj, "build-")
        p = subprocess.run([str(exe)], capture_output=True, text=True, timeout=30)
        if p.returncode != 0:
            raise RuntimeError(f"{face} [{backend}] verify failed rc={p.returncode}\n{p.stdout}\n{p.stderr}")
        print(" ", p.stdout.strip(), flush=True)
        if live_x11 and face in ("shell", "desktop"):
            tree, shot = run_live_x11_face(exe, face, backend, shot_dir)
            assert shot > 1000, f"expected real PNG screenshot for {face} [{backend}], got {shot}B"
            live_trees[face] = tree
    return live_trees


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shell-dir", type=Path, default=Path("/home/zpm/autostack/.wt/live-preview/auto-os/shell"))
    ap.add_argument("--frontend", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/ui-frontend/bin/ui-frontend"))
    ap.add_argument("--sdk", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/plan-1526/sdk-v1"))
    ap.add_argument("--vm-src", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/aav-ui/workspace/aav_ui_recovered/src"))
    ap.add_argument("--target", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/target-desktop"))
    ap.add_argument("--out", type=Path, default=Path("/home/zpm/autostack/plan-artifacts/aace-spark/runs/autoos-shell"))
    ap.add_argument("--backends", nargs="+", default=["aav", "aac", "aa2r"])
    ap.add_argument("--no-live-x11", action="store_true")
    args = ap.parse_args()

    all_trees = {}
    for b in args.backends:
        all_trees[b] = build_and_verify_backend(
            args.shell_dir, b, args.frontend, args.sdk, args.vm_src, args.target, args.out, not args.no_live_x11
        )
    if not args.no_live_x11 and len(args.backends) >= 2:
        ref_b = args.backends[0]
        for face in ("shell", "desktop"):
            ref = all_trees[ref_b][face]
            for b in args.backends[1:]:
                assert all_trees[b][face] == ref, f"AURA tree mismatch for {face}: {ref_b} vs {b}"
        print(f"PASS 3-way AURA tree parity across {args.backends} for shell + desktop", flush=True)


if __name__ == "__main__":
    main()
