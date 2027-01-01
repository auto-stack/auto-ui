"""Generate an in-process multi-face AACE shell-pack Rust crate from unmodified
auto-os/shell/*.at sources across AAV, AAC Release, or AA2R Release.

Implements the exact auto-ui-runtime desktop_protocol::shell_client contract:
  - Desktop, DesktopSurface, Switcher, NotificationCenter, DashboardPanel
  - Component + ShellStateAccess + FaceProjector<C> + ShellSurface
  - pub fn mount_face(id: &str, width: f32, height: f32) -> Option<Box<dyn ShellSurface>>
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

UI_SCRIPTS = Path(__file__).resolve().parent
LANG_SCRIPTS = UI_SCRIPTS.parents[1] / "auto-lang/scripts"
for p in (UI_SCRIPTS, LANG_SCRIPTS):
    if str(p) not in sys.path:
        sys.path.insert(0, str(p))

import aace_link
from aace_app_package import resolve_app
from aace_store_compile import compile_store, emit_store
from aace_store_ir import Program
from aace_ui import digest, write_json

FACES = [
    ("shell", "shell.at", "Desktop", "DesktopMsg"),
    ("desktop", "desktop.at", "DesktopSurface", "DesktopSurfaceMsg"),
    ("switcher", "switcher.at", "Switcher", "SwitcherMsg"),
    ("notification_center", "notification_center.at", "NotificationCenter", "NotificationCenterMsg"),
    ("dashboard", "dashboard.at", "DashboardPanel", "DashboardPanelMsg"),
]


def _shell_state_access_impl(p: Program) -> str:
    """Emit typed ShellStateAccess impl bridging auto_val::Value <-> AACE JSON model."""
    write_arms = []
    vec_arms = []
    read_arms = []
    for key, (ty, _) in p.fields.items():
        if p.defaults[key][0].startswith("back."):
            continue
        k = json.dumps(key)
        if ty in ("str", "Str"):
            write_arms.append(
                f'{k} => {{ if let Ok(v) = value.deserialize_into::<String>() {{ '
                f'self.model[{k}] = V::String(v); self.query_cache.borrow_mut().clear(); }} true }}'
            )
            read_arms.append(f'{k} => self.model[{k}].as_str().map(str::to_owned),')
        elif ty in ("int", "i64", "u64"):
            write_arms.append(
                f'{k} => {{ if let Ok(v) = value.deserialize_into::<i64>() {{ '
                f'self.model[{k}] = V::from(v); self.query_cache.borrow_mut().clear(); }} '
                f'else if let Ok(s) = value.deserialize_into::<String>() {{ '
                f'if let Ok(v) = s.parse::<i64>() {{ self.model[{k}] = V::from(v); self.query_cache.borrow_mut().clear(); }} }} true }}'
            )
        elif ty == "float":
            write_arms.append(
                f'{k} => {{ if let Ok(v) = value.deserialize_into::<f64>() {{ '
                f'self.model[{k}] = V::from(v); self.query_cache.borrow_mut().clear(); }} '
                f'else if let Ok(s) = value.deserialize_into::<String>() {{ '
                f'if let Ok(v) = s.parse::<f64>() {{ self.model[{k}] = V::from(v); self.query_cache.borrow_mut().clear(); }} }} true }}'
            )
        elif ty == "bool":
            write_arms.append(
                f'{k} => {{ if let Ok(v) = value.deserialize_into::<bool>() {{ '
                f'self.model[{k}] = V::Bool(v); self.query_cache.borrow_mut().clear(); }} true }}'
            )
        else:
            write_arms.append(
                f'{k} => {{ if let Ok(v) = value.deserialize_into::<V>() {{ '
                f'self.model[{k}] = v; self.query_cache.borrow_mut().clear(); }} true }}'
            )
            vec_arms.append(
                f'{k} => {{ let arr: Vec<V> = values.into_iter().filter_map(|v| v.deserialize_into::<V>().ok()).collect(); '
                f'self.model[{k}] = V::Array(arr); self.query_cache.borrow_mut().clear(); true }}'
            )

    key_arms = []
    for key_name, mod, handler in getattr(p, "key_bindings", []):
        mname = p.name(mod, handler)
        if mname in p.messages and not p.messages[mname]:
            key_arms.append(f'{json.dumps(key_name)} => {{ self.on(AppMsg::{mname}); true }}')

    return f'''
impl auto_ui_runtime::ui::desktop_protocol::shell_client::ShellStateAccess for App {{
    fn shell_write(&mut self, key: &str, value: auto_ui_runtime::ui::auto_val::Value) -> bool {{
        match key {{
            {chr(10).join("            " + a for a in write_arms)}
            _ => false,
        }}
    }}
    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_ui_runtime::ui::auto_val::Value>) -> bool {{
        match key {{
            {chr(10).join("            " + a for a in vec_arms)}
            _ => false,
        }}
    }}
    fn shell_dispatch(&mut self, event: &str) {{
        let _ = self.dispatch_named(event, None);
    }}
    fn shell_read_str(&self, key: &str) -> Option<String> {{
        match key {{
            {chr(10).join("            " + a for a in read_arms)}
            _ => None,
        }}
    }}
    fn shell_key(&mut self, key: &str) -> bool {{
        match key {{
            {chr(10).join("            " + a for a in key_arms)}
            _ => false,
        }}
    }}
}}
'''


LIB_RS_TEMPLATE = r'''//! AACE-compiled in-process multi-face shell-pack library crate.
//! Backend: __BACKEND__ (zero fallback to AAV on AAC/AA2R).
#![allow(dead_code, non_snake_case, non_camel_case_types, unused_imports, unused_variables, unused_mut)]

pub mod shell;
pub mod desktop;
pub mod switcher;
pub mod notification_center;
pub mod dashboard;
mod palette;

use auto_ui_runtime::ui::{Component, View};
use auto_ui_runtime::ui::desktop_protocol::shell_client::{FaceProjector, ShellStateAccess, ShellSurface};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub const BACKEND: &str = "__BACKEND__";
pub const FACES: &[&str] = &["shell", "desktop", "switcher", "notification_center", "dashboard"];

pub use shell::{App as Desktop, AppMsg as DesktopMsg};
pub use desktop::{App as DesktopSurface, AppMsg as DesktopSurfaceMsg};
pub use switcher::{App as Switcher, AppMsg as SwitcherMsg};
pub use notification_center::{App as NotificationCenter, AppMsg as NotificationCenterMsg};
pub use dashboard::{App as DashboardPanel, AppMsg as DashboardPanelMsg};

fn mem_store() -> &'static Mutex<HashMap<String, String>> {
    static S: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn storage_get(k: &str) -> String {
    mem_store().lock().unwrap_or_else(|e| e.into_inner()).get(k).cloned().unwrap_or_default()
}
pub(crate) fn storage_set(k: &str, v: &str) {
    mem_store().lock().unwrap_or_else(|e| e.into_inner()).insert(k.to_owned(), v.to_owned());
}
pub(crate) fn clipboard_get() -> String { String::new() }
pub(crate) fn clipboard_set(_v: &str) {}
pub(crate) fn tracing() -> bool { false }
pub(crate) fn record_event<M, A>(_e: &M, _a: &A) {}
pub(crate) fn calculation_limit<A>(_a: &A) {
    panic!("AACE shell-pack calculation_limit exceeded");
}
pub(crate) fn display_text<M: Clone + std::fmt::Debug>(text: String, style: &str) -> View<M> {
    View::text_styled(text, style)
}

__AAC_TRAP__

fn mount<C: Component + ShellStateAccess + Default + 'static>(
    width: f32,
    height: f32,
) -> Option<Box<dyn ShellSurface>> {
    let face = FaceProjector::new(C::default(), width, height);
    face.ensure_covered().ok()?;
    Some(Box::new(face))
}

/// Multi-face in-process factory matching `crates/shell-pack::mount_face`.
pub fn mount_face(id: &str, width: f32, height: f32) -> Option<Box<dyn ShellSurface>> {
    match id {
        "shell" => mount::<Desktop>(width, height),
        "desktop" => mount::<DesktopSurface>(width, height),
        "switcher" => mount::<Switcher>(width, height),
        "notification_center" => mount::<NotificationCenter>(width, height),
        "dashboard" => mount::<DashboardPanel>(width, height),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use auto_ui_runtime::ui::desktop_protocol::message::{shell_face, InputMsg};
    use auto_ui_runtime::ui::desktop_protocol::shell_client::{
        ShellFaces, ShellGeometry, ShellStateAccess,
    };
    use auto_ui_runtime::ui::shell_projection::{
        DashboardFace, DashboardSnapshot, DesktopCellEntry, DesktopSurfaceSnapshot, NotesSnapshot,
        ShellEvent, ShellProjection, ShellWin, ShellWrite, SwitcherSnapshot, SHELL_MANIFEST,
    };

    fn geom() -> ShellGeometry {
        ShellGeometry {
            viewport_w: 1280.0,
            viewport_h: 800.0,
            band_h: 56.0,
        }
    }

    fn compiled_faces() -> ShellFaces {
        let g = geom();
        let mut faces = Vec::new();
        for (id, face, w, h) in [
            ("shell", shell_face::SHELL, g.viewport_w, g.band_h),
            ("desktop", shell_face::DESKTOP_SURFACE, g.viewport_w, g.viewport_h),
            ("switcher", shell_face::SWITCHER, g.viewport_w, g.viewport_h),
            ("notification_center", shell_face::NOTIFICATION_CENTER, g.viewport_w, g.viewport_h),
            ("dashboard", shell_face::DASHBOARD, g.viewport_w, g.viewport_h),
        ] {
            faces.push((
                face,
                mount_face(id, w, h).unwrap_or_else(|| panic!("failed to mount AACE face {id}")),
            ));
        }
        ShellFaces::from_faces(g, faces)
    }

    #[test]
    fn mount_face_covers_manifest() {
        assert_eq!(SHELL_MANIFEST.faces.len(), 5);
        let g = geom();
        FaceProjector::new(Desktop::default(), g.viewport_w, g.band_h)
            .ensure_covered()
            .expect("shell coverage gate");
        FaceProjector::new(DesktopSurface::default(), g.viewport_w, g.viewport_h)
            .ensure_covered()
            .expect("desktop coverage gate");
        FaceProjector::new(Switcher::default(), g.viewport_w, g.viewport_h)
            .ensure_covered()
            .expect("switcher coverage gate");
        FaceProjector::new(NotificationCenter::default(), g.viewport_w, g.viewport_h)
            .ensure_covered()
            .expect("notification_center coverage gate");
        FaceProjector::new(DashboardPanel::default(), g.viewport_w, g.viewport_h)
            .ensure_covered()
            .expect("dashboard coverage gate");

        for (id, w, h) in [
            ("shell", g.viewport_w, g.band_h),
            ("desktop", g.viewport_w, g.viewport_h),
            ("switcher", g.viewport_w, g.viewport_h),
            ("notification_center", g.viewport_w, g.viewport_h),
            ("dashboard", g.viewport_w, g.viewport_h),
        ] {
            assert!(mount_face(id, w, h).is_some(), "mount_face({id})");
        }
        assert!(mount_face("no-such-face", 100.0, 100.0).is_none());
    }

    #[test]
    fn shell_state_access_covers_projection_writes() {
        let mut chrome = Desktop::default();
        let proj = ShellProjection {
            fp: "fp-aace-cover".into(),
            wins: vec![ShellWin {
                wid: "3".into(),
                title: "Editor".into(),
                focused: true,
                workspace: Some(1),
                native: false,
                app: "041-auto-edit".into(),
                icon: "lucide:app-window".into(),
                pager: true,
                pinned: false,
                dup_app: false,
            }],
            ..Default::default()
        };
        for w in proj.interpreted_writes() {
            let key = match &w {
                ShellWrite::Scalar(k, _) | ShellWrite::Array(k, _) => (*k).to_owned(),
            };
            if key == "__wm_mru" {
                continue;
            }
            let hit = match w {
                ShellWrite::Scalar(k, v) => chrome.shell_write(&k, v),
                ShellWrite::Array(k, vs) => chrome.shell_write_vec(&k, vs),
            };
            assert!(hit, "AACE Desktop missing ShellStateAccess field {key:?}");
        }
        assert_eq!(chrome.shell_read_str("__desktop_cmd"), Some(String::new()));
    }

    #[test]
    fn compiled_faces_smoke_roundtrip_and_multi_face_bus() {
        let mut faces = compiled_faces();

        // 1. Wire projection round-trip across ALL 5 faces mounted simultaneously in ONE ShellFaces
        let proj = ShellProjection {
            fp: "fp-1".into(),
            wins: vec![ShellWin {
                wid: "w1".into(),
                title: "AutoCalc".into(),
                focused: true,
                workspace: Some(1),
                native: false,
                app: "auto-calc".into(),
                icon: "calculator".into(),
                pager: true,
                pinned: false,
                dup_app: false,
            }],
            ..Default::default()
        };
        let mut payload = Vec::new();
        proj.wire_encode(&mut payload);
        assert!(faces.apply_projection(shell_face::SHELL, &payload));
        let rev = faces.revision(shell_face::SHELL);
        assert!(rev > 0);
        assert!(faces.apply_projection(shell_face::SHELL, &payload));
        assert!(faces.revision(shell_face::SHELL) > rev);

        let mut snap_payload = Vec::new();
        DesktopSurfaceSnapshot {
            bg: "#141d2b".into(),
            label_dark: true,
            cells: vec![
                DesktopCellEntry {
                    spacer: false,
                    id: "auto-calc".into(),
                    icon: "calculator".into(),
                    full: false,
                    label: "计算器".into(),
                    src: "pinned".into(),
                    color: "#3b82f6".into(),
                    c: 0,
                    r: 0,
                },
                DesktopCellEntry {
                    spacer: false,
                    id: "auto-jade".into(),
                    icon: "file-text".into(),
                    full: false,
                    label: "AutoJade".into(),
                    src: "pinned".into(),
                    color: "#10b981".into(),
                    c: 0,
                    r: 1,
                },
            ],
            cell_ids: vec!["auto-calc".into(), "auto-jade".into()],
            cell_cs: vec!["0".into(), "0".into()],
            cell_rs: vec!["0".into(), "1".into()],
            ..Default::default()
        }
        .wire_encode(&mut snap_payload);
        assert!(faces.apply_projection(shell_face::DESKTOP_SURFACE, &snap_payload));
        assert!(faces.apply_clock(shell_face::SHELL, "14:05", "1月1日 周五"));
        assert!(faces.apply_cursor(shell_face::DESKTOP_SURFACE, 24.0, 48.0));
        assert!(faces.drain_commands(shell_face::SHELL).is_empty());

        let list = faces.render(shell_face::SHELL).expect("render shell DrawList");
        assert!(!list.ops.is_empty(), "shell DrawList must be non-empty");
        let _rects = faces.hit_rects(shell_face::SHELL);

        let mut sw_payload = Vec::new();
        SwitcherSnapshot {
            hosted: true,
            visible: true,
            mru_wids: vec!["w1".into(), "w2".into()],
            mru_titles: vec!["AutoCalc".into(), "AutoJade".into()],
            mru_icons: vec!["calculator".into(), "file-text".into()],
            mru_thumbs: vec!["1".into(), "1".into()],
            events: vec![ShellEvent::RebuildMru],
            ..Default::default()
        }
        .wire_encode(&mut sw_payload);
        assert!(faces.apply_projection(shell_face::SWITCHER, &sw_payload));

        let mut notes_payload = Vec::new();
        NotesSnapshot {
            hosted: true,
            visible: true,
            note_ids: vec!["n1".into()],
            note_kinds: vec!["info".into()],
            note_msgs: vec!["AACE in-proc shell ready".into()],
            note_ats: vec!["14:05".into()],
            note_apps: vec!["auto-jade".into()],
            events: vec![ShellEvent::RebuildNotes],
            ..Default::default()
        }
        .wire_encode(&mut notes_payload);
        assert!(faces.apply_projection(shell_face::NOTIFICATION_CENTER, &notes_payload));

        let mut dash_payload = Vec::new();
        DashboardSnapshot {
            hosted: true,
            visible: true,
            faces: vec![
                DashboardFace {
                    id: "clock".into(),
                    title: "时钟".into(),
                    icon: "clock".into(),
                    status: "running".into(),
                    span: "1".into(),
                    tab: "main".into(),
                },
                DashboardFace {
                    id: "calendar".into(),
                    title: "日历".into(),
                    icon: "calendar".into(),
                    status: "running".into(),
                    span: "1".into(),
                    tab: "system".into(),
                },
            ],
            events: vec![ShellEvent::RebuildFaces],
            ..Default::default()
        }
        .wire_encode(&mut dash_payload);
        assert!(faces.apply_projection(shell_face::DASHBOARD, &dash_payload));

        // 2. Verify DrawList renders cleanly for desktop + switcher + notification_center + dashboard
        assert!(!faces.render(shell_face::DESKTOP_SURFACE).unwrap().ops.is_empty());
        assert!(!faces.render(shell_face::SWITCHER).unwrap().ops.is_empty());
        assert!(!faces.render(shell_face::NOTIFICATION_CENTER).unwrap().ops.is_empty());
        assert!(faces.render(shell_face::DASHBOARD).is_some());

        // 3. Verify Switcher keyboard bind routing via real InputMsg::KeyPressed (VK_RETURN = 0x0D -> Pick -> focus\tw2)
        faces.on_input(shell_face::SWITCHER, &InputMsg::KeyPressed { wid: 0, key: 0x0D, modifiers: 0 });
        let sw_cmds = faces.drain_commands(shell_face::SWITCHER);
        assert!(
            sw_cmds.iter().any(|c| c == "focus\tw2"),
            "expected Switcher Pick focus\\tw2, got {sw_cmds:?}"
        );
        // Drain is idempotent
        assert!(faces.drain_commands(shell_face::SWITCHER).is_empty());

        // 4. Verify NotificationCenter Escape bind routing (VK_ESCAPE = 0x1B) and Dashboard Escape dispatch
        let n_rev = faces.revision(shell_face::NOTIFICATION_CENTER);
        faces.on_input(shell_face::NOTIFICATION_CENTER, &InputMsg::KeyPressed { wid: 0, key: 0x1B, modifiers: 0 });
        assert!(faces.revision(shell_face::NOTIFICATION_CENTER) > n_rev);
        let mut dash_direct = DashboardPanel::default();
        dash_direct.shell_dispatch("Escape");
        assert_eq!(dash_direct.shell_read_str("__dashboard_cmd").as_deref(), Some("dashboard_close\n"));
    }

    #[test]
    fn boot_latency_metric_row() {
        let g = geom();
        let t0 = std::time::Instant::now();
        for _ in 0..3 {
            let chrome = mount_face("shell", g.viewport_w, g.band_h);
            let bg = mount_face("desktop", g.viewport_w, g.viewport_h);
            assert!(chrome.is_some() && bg.is_some());
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / 3.0;
        println!("[aace-shell-pack:{BACKEND}] boot 2-face mount={ms:.2}ms");
    }
}
'''


CLIENT_MAIN_RS = r'''//! Outproc 5-face desktop shell client driven by AACE-compiled shell-pack.
//! Invoked by `ui-desktop` compositor via `AUTO_UI_TOOL_BIN`:
//!   aace-shell-client --internal-desktop-shell --autodesk-broker=<pipe>
//! Also supports `--self-check` and `--version` for standalone provenance checks.

use auto_ui_runtime::ui::desktop_protocol::message::shell_face;
use auto_ui_runtime::ui::desktop_protocol::shell_client::{run_shell_outproc_with, ShellFaces};

fn run_desktop_shell(broker_pipe: &str) -> Result<(), String> {
    auto_ui_runtime::install_ui_host_capabilities();
    let cfg = auto_ui_runtime::ui::desktop_config::load();
    let _ = auto_ui_runtime::ui::theme_policy::init_catalog_from_discovery();
    let _ = auto_ui_runtime::ui::theme_policy::boot_from_config(&cfg);
    eprintln!(
        "[aace-shell-client] backend={} pid={} broker={}",
        __CRATE_IDENT__::BACKEND,
        std::process::id(),
        broker_pipe
    );
    run_shell_outproc_with(broker_pipe, |g| {
        let mut faces = Vec::new();
        for (id, face_id, w, h) in [
            ("shell", shell_face::SHELL, g.viewport_w, g.viewport_h),
            ("desktop", shell_face::DESKTOP_SURFACE, g.viewport_w, g.viewport_h),
            ("switcher", shell_face::SWITCHER, g.viewport_w, g.viewport_h),
            ("notification_center", shell_face::NOTIFICATION_CENTER, g.viewport_w, g.viewport_h),
            ("dashboard", shell_face::DASHBOARD, g.viewport_w, g.viewport_h),
        ] {
            let face = __CRATE_IDENT__::mount_face(id, w, h)
                .ok_or_else(|| format!("AACE shell face ({id}) failed coverage gate"))?;
            faces.push((face_id, face));
        }
        eprintln!(
            "[aace-shell-client] backend={} mounted=5 viewport={}x{} band={}",
            __CRATE_IDENT__::BACKEND,
            g.viewport_w,
            g.viewport_h,
            g.band_h
        );
        Ok(ShellFaces::from_faces(g, faces))
    })
}

fn self_check() -> Result<(), String> {
    auto_ui_runtime::install_ui_host_capabilities();
    for id in __CRATE_IDENT__::FACES {
        if __CRATE_IDENT__::mount_face(id, 1280.0, 800.0).is_none() {
            return Err(format!("face {id} failed mount_face"));
        }
    }
    if __CRATE_IDENT__::mount_face("no-such-face", 100.0, 100.0).is_some() {
        return Err("unknown face must be rejected".into());
    }
    println!(
        "aace-shell-client OK backend={} faces={}",
        __CRATE_IDENT__::BACKEND,
        __CRATE_IDENT__::FACES.len()
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--version" => {
            println!("aace-shell-client backend={}", __CRATE_IDENT__::BACKEND);
        }
        [flag] if flag == "--self-check" => {
            if let Err(err) = self_check() {
                eprintln!("[aace-shell-client] {err}");
                std::process::exit(1);
            }
        }
        [flag, broker] if flag == "--internal-desktop-shell" => {
            let pipe = broker.strip_prefix("--autodesk-broker=").unwrap_or(broker);
            if pipe.is_empty() {
                eprintln!("[aace-shell-client] empty broker pipe");
                std::process::exit(2);
            }
            if let Err(err) = run_desktop_shell(pipe) {
                eprintln!("[aace-shell-client] {err}");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("Usage: aace-shell-client --internal-desktop-shell --autodesk-broker=<pipe> | --self-check | --version");
            std::process::exit(2);
        }
    }
}
'''


def generate_shell_pack(shell_dir: Path, backend: str, out: Path, frontend: Path, sdk: Path, vm_src: Path | None, jobs: int, target: Path | None = None, profile: str = "standard"):
    if backend not in ("aav", "aac", "aa2r"):
        raise ValueError(f"invalid backend {backend}")
    if (backend == "aav") != bool(vm_src):
        raise ValueError("use --vm-src only and always with --backend aav")

    t0 = time.perf_counter()
    shell_dir = shell_dir.resolve(strict=True)
    out = out.resolve()
    if out.exists():
        shutil.rmtree(out)
    crate_dir = out / "crate"
    (crate_dir / "src").mkdir(parents=True)
    lib_dir = out / "lib"
    lib_dir.mkdir(parents=True)

    host = aace_link.UI.parent / "auto-lang/crates/auto-host-runtime"
    native_std = aace_link.UI.parent / "auto-lang/crates/auto-native-std"

    face_records = []
    lib_stems = []
    themes_path = None
    for face, fname, wname, _mname in FACES:
        at = shell_dir / fname
        if not at.is_file():
            raise FileNotFoundError(f"missing shell face {at}")
        pkg = resolve_app(at)
        themes_path = Path(pkg["themes"]["path"])
        cdir = out / "compile" / face
        # Unique AAC namespace per face prevents ac8.<hash>.* symbol collision when all 5 link in-process.
        runtime_rs, obj_path = compile_store(
            pkg, frontend, cdir, backend, sdk, vm_src, jobs,
            namespace=f"sp_{face}_", emit_trap=False,
        )
        src_text = at.read_text(encoding="utf-8")
        p = Program(pkg)
        component, inv = emit_store(src_text, pkg)
        state_access = _shell_state_access_impl(p)

        face_rs = (
            runtime_rs
            + "\n#[allow(unused_imports)]\nuse crate::{storage_get, storage_set, clipboard_get, clipboard_set};\n"
            + f'pub const PACKAGE_ID: &str = "auto-os-{face}";\n'
            + f'pub const TITLE: &str = "AutoOS {wname}";\n'
            + 'pub const VERSION: &str = "0.1.0";\n'
            + 'pub const WINDOW: &str = "";\n'
            + component
            + "\n"
            + state_access
        )
        face_rs_path = crate_dir / "src" / f"{face}.rs"
        face_rs_path.write_text(face_rs, encoding="utf-8")

        lib_sha = None
        if obj_path is not None:
            dst = lib_dir / f"libface_{face}.a"
            shutil.copy2(obj_path, dst)
            lib_stems.append(f"face_{face}")
            lib_sha = digest(dst)

        face_records.append({
            "id": face,
            "widget": wname,
            "source": str(at),
            "source_sha256": digest(at),
            "rust": str(face_rs_path),
            "rust_sha256": digest(face_rs_path),
            "library_sha256": lib_sha,
            "fields": len(p.fields),
            "messages": len(p.messages),
            "functions": len(p.functions),
        })

    aac_trap = (
        '#[cfg(target_os = "linux")]\n'
        '#[unsafe(no_mangle)]\n'
        'pub extern "C" fn mn_typed_trap(code: i32) -> ! {\n'
        '    eprintln!("AAC shell-pack typed trap: code={code}");\n'
        '    std::process::exit(101);\n'
        '}\n'
        if backend == "aac" and os.name != "nt" else ""
    )
    lib_rs = (
        LIB_RS_TEMPLATE
        .replace("__BACKEND__", backend)
        .replace("__AAC_TRAP__", aac_trap)
    )
    (crate_dir / "src/lib.rs").write_text(lib_rs, encoding="utf-8")

    crate_name = f"aace-shell-pack-{backend}"
    crate_ident = crate_name.replace("-", "_")
    bin_dir = crate_dir / "src/bin"
    bin_dir.mkdir(parents=True, exist_ok=True)
    client_rs = CLIENT_MAIN_RS.replace("__CRATE_IDENT__", crate_ident)
    (bin_dir / "aace_shell_client.rs").write_text(client_rs, encoding="utf-8")

    manifest = aace_link.manifest(crate_name, retained_grid=True, compact=(profile == "compact")) + f'''
[[bin]]
name = "aace-shell-client"
path = "src/bin/aace_shell_client.rs"

[dependencies.auto-host-runtime]
path = "{host.as_posix()}"

[dependencies.auto-native-std]
path = "{native_std.as_posix()}"
'''
    (crate_dir / "Cargo.toml").write_text(manifest, encoding="utf-8")

    steps = [
        'fn main() {',
        '    if cfg!(target_os = "linux") {',
        '        println!("cargo:rustc-link-arg=-Wl,-z,stack-size=67108864");',
        '    }',
    ]
    if lib_stems:
        steps.append(f'    println!("cargo:rustc-link-search=native={lib_dir.as_posix()}");')
        for stem in lib_stems:
            steps.append(f'    println!("cargo:rustc-link-lib=static={stem}");')
    (crate_dir / "build.rs").write_text("\n".join(steps + ["}", ""]), encoding="utf-8")
    shutil.copyfile(aace_link.UI / "Cargo.lock", crate_dir / "Cargo.lock")
    shutil.copyfile(aace_link.TEMPLATES / "palette.rs", crate_dir / "src/palette.rs")
    aace_link._palettes(crate_dir, themes_path, target or (out / "palette-target"), True)

    elapsed = time.perf_counter() - t0
    manifest_json = {
        "schema": "aace.shell-pack/1",
        "backend": backend,
        "profile": profile,
        "shell_dir": str(shell_dir),
        "crate_dir": str(crate_dir),
        "crate_name": crate_name,
        "manifest_path": str(crate_dir / "Cargo.toml"),
        "client_bin_name": "aace-shell-client" + (".exe" if os.name == "nt" else ""),
        "sdk_digest": digest(sdk / "sdk-manifest.json"),
        "frontend_digest": digest(frontend),
        "compile_seconds": round(elapsed, 3),
        "faces": face_records,
    }
    write_json(out / "shell-pack-build.json", manifest_json)
    return manifest_json


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--shell-dir", type=Path, required=True)
    ap.add_argument("--backend", choices=("aav", "aac", "aa2r"), required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--frontend", type=Path, required=True)
    ap.add_argument("--sdk", type=Path, required=True)
    ap.add_argument("--vm-src", type=Path, default=None)
    ap.add_argument("--target", type=Path, default=None)
    ap.add_argument("--jobs", type=int, default=4, choices=range(1, 9))
    ap.add_argument("--profile", choices=("standard", "compact"), default="standard")
    ap.add_argument("--verify", action="store_true")
    ap.add_argument("--build-client", action="store_true")
    args = ap.parse_args()

    info = generate_shell_pack(args.shell_dir, args.backend, args.out, args.frontend, args.sdk, args.vm_src, args.jobs, target=args.target, profile=args.profile)
    target = args.target or (args.out / "target")
    if args.verify:
        cmd = [
            "cargo", "test", "--offline", "--jobs", str(args.jobs), "--release",
            "--manifest-path", info["manifest_path"],
            "--target-dir", str(target),
            "--", "--nocapture",
        ]
        res = subprocess.run(cmd, check=False)
        if res.returncode != 0:
            raise SystemExit(res.returncode)
    if args.build_client:
        profile_flag = ["--profile", "compact"] if args.profile == "compact" else ["--release"]
        profile_dir = "compact" if args.profile == "compact" else "release"
        cmd = [
            "cargo", "build", "--offline", "--jobs", str(args.jobs), *profile_flag,
            "--bin", "aace-shell-client",
            "--manifest-path", info["manifest_path"],
            "--target-dir", str(target),
        ]
        res = subprocess.run(cmd, check=False)
        if res.returncode != 0:
            raise SystemExit(res.returncode)
        built = target / profile_dir / info["client_bin_name"]
        dest = args.out.resolve() / "bin" / info["client_bin_name"]
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(built, dest)
        info["client_executable"] = str(dest)
        info["client_bytes"] = dest.stat().st_size
        info["client_sha256"] = digest(dest)
    print(json.dumps(info, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
