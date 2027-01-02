//! Native Rust Cargo project stager + in-process theme palette compiler.
//!
//! Direct Rust port of:
//! - `auto-ui/scripts/aace_link.py`
//! - `auto-ui/scripts/aace_app_window.py`
//! - `crates/auto-ui-runtime/examples/aace_hello_window/compile_themes.rs` (now in-process!)

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use auto_ui_compiler::design_tokens::theme_tree::{collect_named_themes, compose_mode, Tree};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::aace_desktop::{AaceDesktopBackend, AaceHostProfile, StageRecord};
use crate::aace_pipeline::{
    posix_path, rust_quote, sha256_bytes_hex, write_json_pretty, TPL_APP_WINDOW_RS,
    TPL_CALC_CHECKS_RS, TPL_PALETTE_RS, TPL_VIDEO_PROBE_RS, TPL_WINDOW_CHECKS_RS,
};

#[derive(Serialize, Deserialize)]
enum PaletteToken {
    Str(String),
    Num(f64),
    Bool(bool),
    Ref(Vec<String>),
    Object(Vec<(String, PaletteToken)>),
    Array(Vec<PaletteToken>),
}

fn pack_theme_tree(value: Tree) -> Result<PaletteToken, String> {
    Ok(match value {
        Tree::Str(s) => PaletteToken::Str(s),
        Tree::Num(n) if n.is_finite() => PaletteToken::Num(n),
        Tree::Num(_) => return Err("aace.palette/non-finite-number".to_owned()),
        Tree::Bool(b) => PaletteToken::Bool(b),
        Tree::Ref(path) => PaletteToken::Ref(path),
        Tree::Object(items) => PaletteToken::Object(
            items
                .into_iter()
                .map(|(k, v)| pack_theme_tree(v).map(|t| (k, t)))
                .collect::<Result<_, _>>()?,
        ),
        Tree::Array(items) => PaletteToken::Array(
            items
                .into_iter()
                .map(pack_theme_tree)
                .collect::<Result<_, _>>()?,
        ),
        Tree::Extend(_) => return Err("aace.palette/unresolved-extend".to_owned()),
    })
}

/// Compile `themes.at` into serialized `palettes.json` directly in-process
/// (<1ms, eliminating the external `aace-palettes-<hash>` Cargo binary build).
pub fn compile_palettes_in_process(themes_path: &Path, dest: &Path) -> Result<(), String> {
    let source = if themes_path.is_dir() {
        themes_path.join("themes.at")
    } else {
        themes_path.to_path_buf()
    };
    let text = std::fs::read_to_string(&source)
        .map_err(|e| format!("aace.palette/read {}: {e}", source.display()))?;
    let trees = collect_named_themes(&source, &text)
        .map_err(|e| format!("aace.palette/parse {}: {e}", source.display()))?;
    if trees.is_empty() {
        return Err(format!(
            "aace.palette/empty: theme package {} contains no named themes",
            source.display()
        ));
    }
    let mut packed: BTreeMap<String, PaletteToken> = BTreeMap::new();
    for (name, tree) in trees {
        for dark in [false, true] {
            compose_mode(&tree, dark)
                .map_err(|e| format!("aace.palette/compose {name} (dark={dark}): {e}"))?;
        }
        packed.insert(name, pack_theme_tree(tree.raw)?);
    }
    let bytes = serde_json::to_vec(&packed)
        .map_err(|e| format!("aace.palette/serialize: {e}"))?;
    std::fs::write(dest, bytes)
        .map_err(|e| format!("aace.palette/write {}: {e}", dest.display()))
}

/// Resolve the safe executable / private storage identifier (`auto-<name>`).
pub fn derive_package_id(pkg_name: &str, is_product_calc: bool) -> Result<String, String> {
    let valid = !pkg_name.is_empty()
        && pkg_name.as_bytes()[0].is_ascii_alphanumeric()
        && pkg_name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !valid {
        return Err(format!("aace.stage/invalid-package-name: {pkg_name:?}"));
    }
    if pkg_name == "calculator" && is_product_calc {
        return Ok("auto-calc".to_owned());
    }
    Ok(format!(
        "auto-{}",
        pkg_name.strip_prefix("auto-").unwrap_or(pkg_name)
    ))
}

/// Determine whether a package JSON represents the product AutoCalc app.
pub fn is_product_calc(package: &Value) -> bool {
    if package.get("name").and_then(|v| v.as_str()) != Some("calculator") {
        return false;
    }
    let Some(modules) = package.get("modules").and_then(|v| v.as_object()) else {
        return true;
    };
    let mut decls = HashSet::new();
    for m in modules.values() {
        if let Some(arr) = m.get("declarations").and_then(|v| v.as_array()) {
            for d in arr {
                if let Some(n) = d.get("name").and_then(|v| v.as_str()) {
                    decls.insert(n);
                }
            }
        }
    }
    ["p64_eval_expr", "eval_err_msg_lang", "append_op"]
        .iter()
        .all(|k| decls.contains(k))
}

/// Build the base `Cargo.toml` manifest (exact parity with `aace_link.py::manifest`).
pub fn build_base_manifest(
    ui_root: &Path,
    crate_name: &str,
    retained_grid: bool,
    video: bool,
    autodown: bool,
    compact: bool,
) -> String {
    let mut features: Vec<&str> = Vec::new();
    let slim = compact && !video;
    if slim {
        features.push("ui-slim");
    }
    if retained_grid && !slim {
        features.push("aace-retained-grid");
    }
    if video {
        features.push("mpv-widget");
    }
    if autodown {
        features.push("autodown");
    }
    if cfg!(target_os = "linux")
        && (std::env::var("AUTO_UI_LINUX_X11").as_deref() == Ok("1")
            || (std::env::var_os("DISPLAY").is_some()
                && std::env::var_os("WAYLAND_DISPLAY").is_none()))
    {
        features.push("linux-x11");
    }
    let mut parts: Vec<String> = Vec::new();
    if slim {
        parts.push("default-features = false".to_owned());
    }
    if !features.is_empty() {
        parts.push(format!(
            "features = {}",
            serde_json::to_string(&features).unwrap()
        ));
    }
    let options = if parts.is_empty() {
        String::new()
    } else {
        format!(", {}", parts.join(", "))
    };
    let crates_path = posix_path(&ui_root.join("crates"));
    let mut autodown_dep = String::new();
    if autodown {
        let candidates = [
            ui_root.parent().map(|p| p.to_path_buf()),
            ui_root
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf()),
        ];
        for base in candidates.into_iter().flatten() {
            let cand = base.join("auto-down/autodown/packages/engine/rust");
            if cand.join("Cargo.toml").is_file() {
                autodown_dep = format!(
                    "\nautodown-core = {{ path = {} }}",
                    rust_quote(&posix_path(&cand))
                );
                break;
            }
        }
    }
    let compact_profile = if compact {
        "\n[profile.compact]\ninherits = \"release\"\nopt-level = \"s\"\nlto = \"thin\"\ncodegen-units = 1\npanic = \"abort\"\nstrip = \"symbols\"\n"
    } else {
        ""
    };
    format!(
        r#"[workspace]
resolver = "2"

[package]
name = "{crate_name}"
version = "0.1.0"
edition = "2021"

[dependencies]
auto-ui-runtime = {{ path = "{crates_path}/auto-ui-runtime"{options} }}
auto-ui-compiler = {{ path = "{crates_path}/auto-ui-compiler" }}{autodown_dep}
serde = {{ version = "1", features = ["derive"] }}
serde_json = {{ version = "1", features = ["preserve_order"] }}

[patch.crates-io]
iced_widget = {{ path = "{crates_path}/patches/iced_widget" }}
iced_wgpu = {{ path = "{crates_path}/patches/iced_wgpu" }}

[profile.dev]
debug = 0
incremental = false

[profile.dev.package.tiny-skia]
opt-level = 3

[profile.dev.package.tiny-skia-path]
opt-level = 3

[profile.dev.package.iced_tiny_skia]
opt-level = 3

[profile.dev.package.ace-syntax-runtime]
opt-level = 3

[profile.release]
opt-level = 2
strip = "symbols"
{compact_profile}"#
    )
}

const WINDOWS_STUB_LIB_RS: &str = r#"#![allow(non_snake_case, dead_code, unused_variables)]
pub mod core {
    #[derive(Debug, Clone)]
    pub struct Error(pub &'static str);
    impl std::fmt::Display for Error {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self.0) }
    }
    impl std::error::Error for Error {}
    pub type Result<T> = std::result::Result<T, Error>;
    #[derive(Debug, Clone, Default)]
    pub struct HSTRING(pub String);
    impl HSTRING {
        pub fn to_string_lossy(&self) -> String { self.0.clone() }
    }
    impl From<&str> for HSTRING {
        fn from(s: &str) -> Self { Self(s.to_owned()) }
    }
}
pub mod Storage {
    pub mod Streams {
        use crate::core::{Error, Result};
        pub struct InputStream;
        pub struct AsyncOp<T>(std::marker::PhantomData<T>);
        impl<T> AsyncOp<T> {
            pub fn get(&self) -> Result<T> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
        }
        pub struct DataReader;
        impl DataReader {
            pub fn CreateDataReader(_s: &InputStream) -> Result<Self> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn LoadAsync(&self, _n: u32) -> Result<AsyncOp<u32>> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn ReadBytes(&self, _b: &mut [u8]) -> Result<()> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
        }
    }
}
pub mod Media {
    pub mod Devices {
        use crate::core::{Error, HSTRING, Result};
        pub enum AudioDeviceRole { Default }
        pub struct MediaDevice;
        impl MediaDevice {
            pub fn GetDefaultAudioRenderId(_r: AudioDeviceRole) -> Result<HSTRING> {
                Err(Error("windows WinRT API unavailable on non-Windows host"))
            }
        }
    }
    pub mod SpeechSynthesis {
        use crate::core::{Error, HSTRING, Result};
        use crate::Storage::Streams::{AsyncOp, InputStream};
        #[derive(Clone, Copy)]
        pub enum VoiceGender { Male, Female }
        #[derive(Clone)]
        pub struct VoiceInformation;
        impl VoiceInformation {
            pub fn Id(&self) -> Result<HSTRING> { Ok(HSTRING::default()) }
            pub fn DisplayName(&self) -> Result<HSTRING> { Ok(HSTRING::default()) }
            pub fn Language(&self) -> Result<HSTRING> { Ok(HSTRING::default()) }
            pub fn Gender(&self) -> Result<VoiceGender> { Ok(VoiceGender::Male) }
        }
        pub struct SpeechSynthesizerOptions;
        impl SpeechSynthesizerOptions {
            pub fn SetSpeakingRate(&self, _r: f64) -> Result<()> { Ok(()) }
        }
        pub struct SpeechSynthesisStream;
        impl SpeechSynthesisStream {
            pub fn Size(&self) -> Result<u64> { Ok(0) }
            pub fn GetInputStreamAt(&self, _o: u64) -> Result<InputStream> { Ok(InputStream) }
        }
        pub struct SpeechSynthesizer;
        impl SpeechSynthesizer {
            pub fn new() -> Result<Self> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn DefaultVoice() -> Result<VoiceInformation> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn AllVoices() -> Result<Vec<VoiceInformation>> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn SetVoice(&self, _v: &VoiceInformation) -> Result<()> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn Options(&self) -> Result<SpeechSynthesizerOptions> { Err(Error("windows WinRT API unavailable on non-Windows host")) }
            pub fn SynthesizeTextToStreamAsync(&self, _t: &HSTRING) -> Result<AsyncOp<SpeechSynthesisStream>> {
                Err(Error("windows WinRT API unavailable on non-Windows host"))
            }
        }
    }
}
"#;

pub struct StageInputs<'a> {
    pub ui_root: &'a Path,
    pub out_dir: &'a Path,
    pub backend: AaceDesktopBackend,
    pub profile: AaceHostProfile,
    pub package: &'a Value,
    pub runtime_rs: &'a str,
    pub component_rs: &'a str,
    pub view_inventory: &'a Value,
    pub static_lib: Option<&'a Path>,
    pub frontend_seconds: f64,
    pub compile_seconds: f64,
}

/// Stage the complete offline Cargo project in `out_dir/project` and write `stage.json` + `view.json`.
pub fn stage_desktop_project(inp: &StageInputs<'_>) -> Result<StageRecord, String> {
    let pkg_name = inp
        .package
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "aace.stage/missing-package-name".to_owned())?;
    let pkg_version = inp
        .package
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("0.1.0");
    let pkg_sha = inp
        .package
        .get("package_sha256")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let calc = is_product_calc(inp.package);
    let pkg_id = derive_package_id(pkg_name, calc)?;

    let desktop = inp
        .package
        .get("themes")
        .and_then(|v| v.get("desktop"))
        .and_then(|v| v.as_object());
    let title = desktop
        .and_then(|d| d.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or(pkg_name);
    let window_mode = desktop
        .and_then(|d| d.get("window"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let app_tail = format!(
        "\n#[allow(unused_imports)]\nuse crate::{{storage_get, storage_set, clipboard_get, clipboard_set}};\npub const PACKAGE_ID: &str = {};\npub const TITLE: &str = {};\npub const VERSION: &str = {};\npub const WINDOW: &str = {};\n{}\n",
        rust_quote(&pkg_id),
        rust_quote(title),
        rust_quote(pkg_version),
        rust_quote(window_mode),
        inp.component_rs
    );

    let out_abs = std::fs::canonicalize(inp.out_dir).unwrap_or_else(|_| inp.out_dir.to_path_buf());
    let folder = out_abs.join("project");
    let src_dir = folder.join("src");
    std::fs::create_dir_all(&src_dir)
        .map_err(|e| format!("aace.stage/mkdir {}: {e}", src_dir.display()))?;

    let full_app_rs = format!("{}\n{}", inp.runtime_rs, app_tail);
    std::fs::write(src_dir.join("app.rs"), full_app_rs.as_bytes())
        .map_err(|e| format!("aace.stage/write-app-rs: {e}"))?;
    write_json_pretty(&out_abs.join("view.json"), inp.view_inventory)?;

    let controls = inp
        .view_inventory
        .get("controls")
        .and_then(|v| v.as_object());
    let has_video = controls
        .and_then(|c| c.get("video"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        > 0;
    let has_autodown = controls
        .and_then(|c| c.get("autodown"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        > 0
        || controls
            .and_then(|c| c.get("autodown_editor"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            > 0;

    let crate_name = format!(
        "aace-app-{}",
        &sha256_bytes_hex(folder.to_string_lossy().as_bytes())[..16]
    );
    let sibling_root = inp
        .ui_root
        .parent()
        .ok_or_else(|| "aace.stage/missing-ui-parent".to_owned())?;
    let host_crate = sibling_root.join("auto-lang/crates/auto-host-runtime");
    let native_std_crate = sibling_root.join("auto-lang/crates/auto-native-std");
    let mut manifest = build_base_manifest(
        inp.ui_root,
        &crate_name,
        true,
        has_video,
        has_autodown,
        inp.profile == AaceHostProfile::Compact,
    );
    manifest.push_str(&format!(
        "\n[dependencies.auto-host-runtime]\npath = {}\n\n[dependencies.auto-native-std]\npath = {}\n\n[dependencies.tempfile]\nversion = \"3\"\n",
        rust_quote(&posix_path(&host_crate)),
        rust_quote(&posix_path(&native_std_crate)),
    ));

    // Sidecar dependencies & non-Windows `windows` WinRT stub
    let sidecars = inp
        .package
        .get("rust_sidecars")
        .and_then(|v| v.as_object())
        .filter(|m| !m.is_empty());
    if sidecars.is_some() {
        let mut extra: Vec<String> = Vec::new();
        let mut seen_deps: HashSet<String> = HashSet::new();
        if let Some(deps_arr) = inp
            .package
            .get("rust_sidecar_deps")
            .and_then(|v| v.as_array())
        {
            for pair in deps_arr {
                let Some(arr) = pair.as_array() else { continue };
                if arr.len() < 2 {
                    continue;
                }
                let Some(dname) = arr[0].as_str() else { continue };
                let Some(dspec) = arr[1].as_str() else { continue };
                if !seen_deps.insert(dname.to_owned()) {
                    continue;
                }
                if manifest.contains(&format!("{dname} ="))
                    || manifest.contains(&format!("[dependencies.{dname}]"))
                {
                    continue;
                }
                if !cfg!(windows) && dname == "windows" {
                    let stub_dir = folder.join("windows_stub");
                    std::fs::create_dir_all(stub_dir.join("src"))
                        .map_err(|e| format!("aace.stage/mkdir-win-stub: {e}"))?;
                    std::fs::write(
                        stub_dir.join("Cargo.toml"),
                        "[package]\nname = \"windows\"\nversion = \"0.58.0\"\nedition = \"2021\"\n",
                    )
                    .map_err(|e| format!("aace.stage/write-win-stub-toml: {e}"))?;
                    std::fs::write(stub_dir.join("src/lib.rs"), WINDOWS_STUB_LIB_RS)
                        .map_err(|e| format!("aace.stage/write-win-stub-lib: {e}"))?;
                    extra.push("windows = { path = \"windows_stub\" }".to_owned());
                    continue;
                }
                extra.push(format!("{dname} = {dspec}"));
            }
        }
        if !seen_deps.contains("tokio")
            && !manifest.contains("tokio =")
            && !manifest.contains("[dependencies.tokio]")
        {
            extra.push("tokio = { version = \"1\", features = [\"rt\", \"rt-multi-thread\"] }".to_owned());
        }
        if !extra.is_empty() {
            let block = format!("[dependencies]\n{}\n", extra.join("\n"));
            manifest = manifest.replacen("[dependencies]\n", &block, 1);
        }
    }

    // build.rs
    let mut build_steps = vec![
        "fn main() {".to_owned(),
        "    if cfg!(target_env = \"msvc\") {".to_owned(),
        "        println!(\"cargo:rustc-link-arg=/STACK:67108864\");".to_owned(),
        "    } else if cfg!(target_os = \"linux\") {".to_owned(),
        "        println!(\"cargo:rustc-link-arg=-Wl,-z,stack-size=67108864\");".to_owned(),
        "    }".to_owned(),
    ];
    let pkg_root = inp
        .package
        .get("root")
        .and_then(|v| v.as_str())
        .map(PathBuf::from);
    if cfg!(windows) {
        if let Some(icon) = pkg_root.as_ref().map(|r| r.join("desktop/calculator.ico")) {
            if icon.is_file() {
                manifest.push_str("\n[build-dependencies]\nembed-resource = \"3\"\n");
                std::fs::copy(&icon, folder.join("app.ico"))
                    .map_err(|e| format!("aace.stage/copy-ico: {e}"))?;
                std::fs::write(folder.join("app.rc"), "1 ICON \"app.ico\"\n")
                    .map_err(|e| format!("aace.stage/write-rc: {e}"))?;
                build_steps.push("    println!(\"cargo:rerun-if-changed=app.ico\");".to_owned());
                build_steps.push("    println!(\"cargo:rerun-if-changed=app.rc\");".to_owned());
                build_steps.push(
                    "    embed_resource::compile(\"app.rc\", embed_resource::NONE)".to_owned(),
                );
                build_steps.push(
                    "        .manifest_required().expect(\"embed desktop icon\");".to_owned(),
                );
            }
        }
    }
    if let Some(obj) = inp.static_lib {
        let abs = std::fs::canonicalize(obj)
            .map_err(|e| format!("aace.stage/canonicalize-lib {}: {e}", obj.display()))?;
        let posix = posix_path(&abs);
        if !abs.is_file() || posix.contains('\n') || posix.contains('\r') {
            return Err(format!("aace.stage/invalid-object: {}", abs.display()));
        }
        build_steps.push(format!("    let object = {};", rust_quote(&posix)));
        build_steps.push("    println!(\"cargo:rerun-if-changed={}\", object);".to_owned());
        if cfg!(windows) {
            build_steps.push("    println!(\"cargo:rustc-link-arg={}\", object);".to_owned());
        } else {
            let stem = abs
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("app")
                .strip_prefix("lib")
                .unwrap_or("app");
            let parent_posix = posix_path(abs.parent().unwrap_or(Path::new(".")));
            build_steps.push(format!(
                "    println!(\"cargo:rustc-link-search=native={parent_posix}\");"
            ));
            build_steps.push(format!(
                "    println!(\"cargo:rustc-link-lib=static={stem}\");"
            ));
        }
    }
    build_steps.push("}".to_owned());
    build_steps.push(String::new());
    std::fs::write(folder.join("build.rs"), build_steps.join("\n"))
        .map_err(|e| format!("aace.stage/write-build-rs: {e}"))?;
    std::fs::write(folder.join("Cargo.toml"), &manifest)
        .map_err(|e| format!("aace.stage/write-cargo-toml: {e}"))?;
    std::fs::copy(inp.ui_root.join("Cargo.lock"), folder.join("Cargo.lock"))
        .map_err(|e| format!("aace.stage/copy-cargo-lock: {e}"))?;
    std::fs::write(src_dir.join("palette.rs"), TPL_PALETTE_RS)
        .map_err(|e| format!("aace.stage/write-palette-rs: {e}"))?;

    // main.rs = embedded desktop shell + checks + optional video probe + sidecar mods
    let mut main_rs = String::with_capacity(TPL_APP_WINDOW_RS.len() + 4096);
    main_rs.push_str(TPL_APP_WINDOW_RS);
    main_rs.push('\n');
    main_rs.push_str(if calc {
        TPL_CALC_CHECKS_RS
    } else {
        TPL_WINDOW_CHECKS_RS
    });
    if has_video {
        main_rs.push('\n');
        main_rs.push_str(TPL_VIDEO_PROBE_RS);
    }
    if let Some(sc_map) = sidecars {
        let mut names: Vec<&String> = sc_map.keys().collect();
        names.sort();
        for sc_name in names {
            if let Some(sc_path) = sc_map[sc_name].get("path").and_then(|v| v.as_str()) {
                std::fs::copy(sc_path, src_dir.join(format!("{sc_name}.rs")))
                    .map_err(|e| format!("aace.stage/copy-sidecar {sc_name}: {e}"))?;
                main_rs.push_str(&format!("\nmod {sc_name};\n"));
            }
        }
    }
    std::fs::write(src_dir.join("main.rs"), main_rs.as_bytes())
        .map_err(|e| format!("aace.stage/write-main-rs: {e}"))?;

    // Compile palettes directly in-process!
    let themes_path = inp
        .package
        .get("themes")
        .and_then(|v| v.get("path"))
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .ok_or_else(|| "aace.stage/missing-themes-path".to_owned())?;
    compile_palettes_in_process(&themes_path, &src_dir.join("palettes.json"))?;

    let manifest_path = std::fs::canonicalize(folder.join("Cargo.toml"))
        .unwrap_or_else(|_| folder.join("Cargo.toml"));
    let bin_name = format!("{crate_name}{}", if cfg!(windows) { ".exe" } else { "" });
    let stage = StageRecord {
        schema: "aace.desktop.stage/1".to_owned(),
        backend: inp.backend.as_str().to_owned(),
        profile: inp.profile.as_str().to_owned(),
        package: pkg_sha.to_owned(),
        package_id: pkg_id,
        crate_name,
        manifest_path: manifest_path.display().to_string(),
        bin_name,
        release: true,
        frontend_seconds: inp.frontend_seconds,
        compile_seconds: inp.compile_seconds,
    };
    write_json_pretty(&out_abs.join("stage.json"), &stage)?;
    Ok(stage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_process_palette_compiler_expands_official_themes() {
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let themes_dir = ui_root.join("packages/themes");
        let td = tempfile::tempdir().expect("tempdir");
        let dest = td.path().join("palettes.json");
        compile_palettes_in_process(&themes_dir, &dest).expect("compile palettes in process");
        let raw = std::fs::read_to_string(&dest).expect("read palettes.json");
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        let obj = parsed.as_object().expect("palettes object");
        assert!(obj.contains_key("Auto"), "expected Auto theme in {obj:?}");
    }

    #[test]
    fn derive_package_id_normalizes_auto_prefix_and_calc() {
        assert_eq!(derive_package_id("counter", false).unwrap(), "auto-counter");
        assert_eq!(derive_package_id("auto-term", false).unwrap(), "auto-term");
        assert_eq!(derive_package_id("calculator", true).unwrap(), "auto-calc");
        assert!(derive_package_id("../bad", false).is_err());
    }
}
