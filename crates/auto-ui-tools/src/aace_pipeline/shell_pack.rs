//! Native Rust AACE multi-face shell-pack generator (`auto-os/shell/*.at`).
//!
//! Direct Rust port of `auto-ui/scripts/aace_shell_pack.py` — zero Python!
//! Compiles all 5 unmodified AutoOS shell faces (`shell`, `desktop`, `switcher`,
//! `notification_center`, `dashboard`) into a single in-process Rust library crate
//! plus `aace-shell-client` outproc binary across AAV, AAC Release, or AA2R Release.

use std::path::Path;
use std::time::Instant;

use auto_host_runtime::aace_cli::ValidatedAaceSdk;

use crate::aace_desktop::{
    AaceDesktopBackend, AaceHostProfile, ShellPackFaceRecord, ShellPackRecord,
};
use crate::aace_pipeline::package::resolve_app_package;
use crate::aace_pipeline::project_stage::{build_base_manifest, compile_palettes_in_process};
use crate::aace_pipeline::store_compile::compile_store_app;
use crate::aace_pipeline::store_ir::StoreProgram;
use crate::aace_pipeline::store_view::emit_store_view;
use crate::aace_pipeline::{
    posix_path, rust_quote, sha256_file_hex, write_json_pretty, TPL_PALETTE_RS,
};

const FACES: &[(&str, &str, &str)] = &[
    ("shell", "shell.at", "Desktop"),
    ("desktop", "desktop.at", "DesktopSurface"),
    ("switcher", "switcher.at", "Switcher"),
    ("notification_center", "notification_center.at", "NotificationCenter"),
    ("dashboard", "dashboard.at", "DashboardPanel"),
];

fn shell_state_access_impl(p: &StoreProgram) -> String {
    let mut write_arms = Vec::new();
    let mut vec_arms = Vec::new();
    let mut read_arms = Vec::new();

    for f in &p.fields {
        if f.default_module.starts_with("back.") {
            continue;
        }
        let k = rust_quote(&f.key);
        match f.ty.as_str() {
            "str" | "Str" => {
                write_arms.push(format!(
                    "{k} => {{ if let Ok(v) = value.deserialize_into::<String>() {{ self.model[{k}] = V::String(v); self.query_cache.borrow_mut().clear(); }} true }}"
                ));
                read_arms.push(format!("{k} => self.model[{k}].as_str().map(str::to_owned),"));
            }
            "int" | "i64" | "u64" => {
                write_arms.push(format!(
                    "{k} => {{ if let Ok(v) = value.deserialize_into::<i64>() {{ self.model[{k}] = V::from(v); self.query_cache.borrow_mut().clear(); }} else if let Ok(s) = value.deserialize_into::<String>() {{ if let Ok(v) = s.parse::<i64>() {{ self.model[{k}] = V::from(v); self.query_cache.borrow_mut().clear(); }} }} true }}"
                ));
            }
            "float" => {
                write_arms.push(format!(
                    "{k} => {{ if let Ok(v) = value.deserialize_into::<f64>() {{ self.model[{k}] = V::from(v); self.query_cache.borrow_mut().clear(); }} else if let Ok(s) = value.deserialize_into::<String>() {{ if let Ok(v) = s.parse::<f64>() {{ self.model[{k}] = V::from(v); self.query_cache.borrow_mut().clear(); }} }} true }}"
                ));
            }
            "bool" => {
                write_arms.push(format!(
                    "{k} => {{ if let Ok(v) = value.deserialize_into::<bool>() {{ self.model[{k}] = V::Bool(v); self.query_cache.borrow_mut().clear(); }} true }}"
                ));
            }
            _ => {
                write_arms.push(format!(
                    "{k} => {{ if let Ok(v) = value.deserialize_into::<V>() {{ self.model[{k}] = v; self.query_cache.borrow_mut().clear(); }} true }}"
                ));
                vec_arms.push(format!(
                    "{k} => {{ let arr: Vec<V> = values.into_iter().filter_map(|v| v.deserialize_into::<V>().ok()).collect(); self.model[{k}] = V::Array(arr); self.query_cache.borrow_mut().clear(); true }}"
                ));
            }
        }
    }

    let mut key_arms = Vec::new();
    for (key_name, mod_name, handler) in &p.key_bindings {
        let mname = p.name(mod_name, handler);
        if p.messages.get(&mname).is_some_and(|v| v.is_empty()) {
            key_arms.push(format!(
                "{} => {{ self.on(AppMsg::{mname}); true }}",
                rust_quote(key_name)
            ));
        }
    }

    format!(
        r#"
impl auto_ui_runtime::ui::desktop_protocol::shell_client::ShellStateAccess for App {{
    fn shell_write(&mut self, key: &str, value: auto_ui_runtime::ui::auto_val::Value) -> bool {{
        match key {{
            {write_body}
            _ => false,
        }}
    }}
    fn shell_write_vec(&mut self, key: &str, values: Vec<auto_ui_runtime::ui::auto_val::Value>) -> bool {{
        match key {{
            {vec_body}
            _ => false,
        }}
    }}
    fn shell_dispatch(&mut self, event: &str) {{
        let _ = self.dispatch_named(event, None);
    }}
    fn shell_read_str(&self, key: &str) -> Option<String> {{
        match key {{
            {read_body}
            _ => None,
        }}
    }}
    fn shell_key(&mut self, key: &str) -> bool {{
        match key {{
            {key_body}
            _ => false,
        }}
    }}
}}
"#,
        write_body = write_arms.join("\n            "),
        vec_body = vec_arms.join("\n            "),
        read_body = read_arms.join("\n            "),
        key_body = key_arms.join("\n            "),
    )
}

const LIB_RS_TEMPLATE: &str = r##"//! AACE-compiled in-process multi-face shell-pack library crate.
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

        assert!(!faces.render(shell_face::DESKTOP_SURFACE).unwrap().ops.is_empty());
        assert!(!faces.render(shell_face::SWITCHER).unwrap().ops.is_empty());
        assert!(!faces.render(shell_face::NOTIFICATION_CENTER).unwrap().ops.is_empty());
        assert!(faces.render(shell_face::DASHBOARD).is_some());

        faces.on_input(shell_face::SWITCHER, &InputMsg::KeyPressed { wid: 0, key: 0x0D, modifiers: 0 });
        let sw_cmds = faces.drain_commands(shell_face::SWITCHER);
        assert!(
            sw_cmds.iter().any(|c| c == "focus\tw2"),
            "expected Switcher Pick focus\\tw2, got {sw_cmds:?}"
        );
        assert!(faces.drain_commands(shell_face::SWITCHER).is_empty());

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
"##;

const CLIENT_MAIN_RS: &str = r#"//! Outproc 5-face desktop shell client driven by AACE-compiled shell-pack.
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
"#;

/// Generate a 5-face AACE shell-pack Rust crate purely in Rust (zero Python!).
pub fn generate_shell_pack_native(
    ui_root: &Path,
    shell_dir: &Path,
    backend: AaceDesktopBackend,
    profile: AaceHostProfile,
    out_dir: &Path,
    frontend: &Path,
    sdk: &ValidatedAaceSdk,
    vm_src: Option<&Path>,
    jobs: usize,
) -> Result<ShellPackRecord, String> {
    if backend.requires_vm_src() != vm_src.is_some() {
        return Err("aace.shell_pack/vm-src-mismatch".to_owned());
    }
    let t0 = Instant::now();
    let shell_dir = std::fs::canonicalize(shell_dir)
        .map_err(|e| format!("aace.shell_pack/resolve-shell-dir {}: {e}", shell_dir.display()))?;
    if out_dir.exists() {
        std::fs::remove_dir_all(out_dir)
            .map_err(|e| format!("aace.shell_pack/clean-out {}: {e}", out_dir.display()))?;
    }
    let crate_dir = out_dir.join("crate");
    let src_dir = crate_dir.join("src");
    let bin_dir = src_dir.join("bin");
    let lib_dir = out_dir.join("lib");
    std::fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("aace.shell_pack/mkdir-src: {e}"))?;
    std::fs::create_dir_all(&lib_dir)
        .map_err(|e| format!("aace.shell_pack/mkdir-lib: {e}"))?;

    let lang_root = ui_root
        .parent()
        .ok_or("aace.shell_pack/missing-ui-parent")?
        .join("auto-lang");
    let host_crate = lang_root.join("crates/auto-host-runtime");
    let native_std_crate = lang_root.join("crates/auto-native-std");

    let mut face_records = Vec::with_capacity(FACES.len());
    let mut lib_stems = Vec::new();
    let mut themes_path = None;

    for &(face, fname, wname) in FACES {
        let at = shell_dir.join(fname);
        if !at.is_file() {
            return Err(format!("aace.shell_pack/missing-face {}", at.display()));
        }
        let pkg = resolve_app_package(ui_root, &at)?;
        if let Some(tp) = pkg.get("themes").and_then(|v| v.get("path")).and_then(|v| v.as_str()) {
            themes_path = Some(std::path::PathBuf::from(tp));
        }
        let cdir = out_dir.join("compile").join(face);
        let ns = format!("sp_{face}_");
        let (mut program, runtime_rs, obj_path) = compile_store_app(
            &pkg,
            frontend,
            &cdir,
            backend,
            sdk,
            vm_src,
            jobs,
            &ns,
            false,
            &[],
        )?;
        let (component, _inv) = emit_store_view(&mut program, &[])?;
        let state_access = shell_state_access_impl(&program);

        let face_rs = format!(
            "{runtime_rs}\n#[allow(unused_imports)]\nuse crate::{{storage_get, storage_set, clipboard_get, clipboard_set}};\npub const PACKAGE_ID: &str = \"auto-os-{face}\";\npub const TITLE: &str = \"AutoOS {wname}\";\npub const VERSION: &str = \"0.1.0\";\npub const WINDOW: &str = \"\";\n{component}\n{state_access}"
        );
        let face_rs_path = src_dir.join(format!("{face}.rs"));
        std::fs::write(&face_rs_path, face_rs.as_bytes())
            .map_err(|e| format!("aace.shell_pack/write-face {face}: {e}"))?;

        let mut lib_sha = None;
        if let Some(ref lib_src) = obj_path {
            let dst = lib_dir.join(format!("libface_{face}.a"));
            std::fs::copy(lib_src, &dst)
                .map_err(|e| format!("aace.shell_pack/copy-lib {face}: {e}"))?;
            lib_stems.push(format!("face_{face}"));
            lib_sha = Some(sha256_file_hex(&dst)?);
        }

        face_records.push(ShellPackFaceRecord {
            id: face.to_owned(),
            widget: wname.to_owned(),
            source: at.display().to_string(),
            source_sha256: sha256_file_hex(&at)?,
            rust: face_rs_path.display().to_string(),
            rust_sha256: sha256_file_hex(&face_rs_path)?,
            library_sha256: lib_sha,
            fields: program.fields.len(),
            messages: program.messages.len(),
            functions: program.functions.len(),
        });
    }

    let aac_trap = if backend == AaceDesktopBackend::Aac && !cfg!(windows) {
        "#[cfg(target_os = \"linux\")]\n#[unsafe(no_mangle)]\npub extern \"C\" fn mn_typed_trap(code: i32) -> ! {\n    eprintln!(\"AAC shell-pack typed trap: code={code}\");\n    std::process::exit(101);\n}\n"
    } else {
        ""
    };
    let lib_rs = LIB_RS_TEMPLATE
        .replace("__BACKEND__", backend.as_str())
        .replace("__AAC_TRAP__", aac_trap);
    std::fs::write(src_dir.join("lib.rs"), lib_rs.as_bytes())
        .map_err(|e| format!("aace.shell_pack/write-lib-rs: {e}"))?;

    let crate_name = format!("aace-shell-pack-{}", backend.as_str());
    let crate_ident = crate_name.replace('-', "_");
    let client_rs = CLIENT_MAIN_RS.replace("__CRATE_IDENT__", &crate_ident);
    std::fs::write(bin_dir.join("aace_shell_client.rs"), client_rs.as_bytes())
        .map_err(|e| format!("aace.shell_pack/write-client-rs: {e}"))?;

    let base_manifest = build_base_manifest(
        ui_root,
        &crate_name,
        true,
        false,
        false,
        profile == AaceHostProfile::Compact,
    );
    let manifest = format!(
        r#"{base_manifest}
[[bin]]
name = "aace-shell-client"
path = "src/bin/aace_shell_client.rs"

[dependencies.auto-host-runtime]
path = "{host}"

[dependencies.auto-native-std]
path = "{native_std}"
"#,
        host = posix_path(&host_crate),
        native_std = posix_path(&native_std_crate),
    );
    let manifest_path = crate_dir.join("Cargo.toml");
    std::fs::write(&manifest_path, manifest.as_bytes())
        .map_err(|e| format!("aace.shell_pack/write-cargo-toml: {e}"))?;

    let mut build_steps = vec![
        "fn main() {".to_owned(),
        "    if cfg!(target_os = \"linux\") {".to_owned(),
        "        println!(\"cargo:rustc-link-arg=-Wl,-z,stack-size=67108864\");".to_owned(),
        "    }".to_owned(),
    ];
    if !lib_stems.is_empty() {
        build_steps.push(format!(
            "    println!(\"cargo:rustc-link-search=native={}\");",
            posix_path(&lib_dir)
        ));
        for stem in &lib_stems {
            build_steps.push(format!(
                "    println!(\"cargo:rustc-link-lib=static={stem}\");"
            ));
        }
    }
    build_steps.push("}".to_owned());
    build_steps.push(String::new());
    std::fs::write(crate_dir.join("build.rs"), build_steps.join("\n"))
        .map_err(|e| format!("aace.shell_pack/write-build-rs: {e}"))?;

    std::fs::copy(ui_root.join("Cargo.lock"), crate_dir.join("Cargo.lock"))
        .map_err(|e| format!("aace.shell_pack/copy-cargo-lock: {e}"))?;
    std::fs::write(src_dir.join("palette.rs"), TPL_PALETTE_RS)
        .map_err(|e| format!("aace.shell_pack/write-palette-rs: {e}"))?;

    let tp = themes_path.ok_or("aace.shell_pack/missing-themes-path")?;
    compile_palettes_in_process(&tp, &crate_dir.join("palettes.json"))?;

    let elapsed = (t0.elapsed().as_secs_f64() * 1000.0).round() / 1000.0;
    let client_bin_name = if cfg!(windows) {
        "aace-shell-client.exe".to_owned()
    } else {
        "aace-shell-client".to_owned()
    };
    let record = ShellPackRecord {
        schema: "aace.shell-pack/1".to_owned(),
        backend: backend.as_str().to_owned(),
        profile: profile.as_str().to_owned(),
        shell_dir: shell_dir.display().to_string(),
        crate_dir: crate_dir.display().to_string(),
        crate_name,
        manifest_path: manifest_path.display().to_string(),
        client_bin_name,
        sdk_digest: sha256_file_hex(&sdk.sdk_root.join("sdk-manifest.json"))?,
        frontend_digest: sha256_file_hex(frontend)?,
        compile_seconds: elapsed,
        faces: face_records,
    };
    write_json_pretty(&out_dir.join("shell-pack-build.json"), &record)?;
    Ok(record)
}
