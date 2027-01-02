//! Formal CLI subcommand for building, checking, and running unmodified
//! AutoUI desktop applications through the AACE AAV / AAC / AA2R backends.
//!
//! Enforces the zero-fallback contract:
//! - Every invocation validates the offline `m8.aace-sdk/1` manifest via
//!   `auto_host_runtime::aace_cli::validate_sdk_manifest` before building.
//! - `--vm-src` is required for `--backend aav` and explicitly rejected for
//!   `--backend aac` / `--backend aa2r` so native Release builds cannot link
//!   or fall back to the VM runtime.
//! - Every produced executable is verified against `build.json` (backend
//!   identity + SHA-256 digest of the linked binary).

use std::path::{Path, PathBuf};
use std::process::Command;

use auto_host_runtime::aace_cli::{sha256_file_hex, validate_sdk_manifest, ValidatedAaceSdk};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AaceDesktopBackend {
    Aav,
    Aac,
    Aa2r,
}

impl AaceDesktopBackend {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aav" => Ok(Self::Aav),
            "aac" => Ok(Self::Aac),
            "aa2r" => Ok(Self::Aa2r),
            other => Err(format!(
                "aace.desktop/invalid-backend: unknown backend '{other}' (expected aav, aac, or aa2r)"
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aav => "aav",
            Self::Aac => "aac",
            Self::Aa2r => "aa2r",
        }
    }

    pub const fn requires_vm_src(self) -> bool {
        matches!(self, Self::Aav)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AaceHostProfile {
    Standard,
    Compact,
}

impl AaceHostProfile {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "standard" => Ok(Self::Standard),
            "compact" => Ok(Self::Compact),
            other => Err(format!(
                "aace.desktop/invalid-profile: unknown profile '{other}' (expected standard or compact)"
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Compact => "compact",
        }
    }
}

fn default_profile_str() -> String {
    "standard".to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AaceDesktopAction {
    Check,
    Build,
    Run,
    ShellPack,
    InstallToolchain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AaceDesktopArgs {
    pub action: AaceDesktopAction,
    pub source: PathBuf,
    pub backend: AaceDesktopBackend,
    pub profile: AaceHostProfile,
    pub out: Option<PathBuf>,
    pub sdk: Option<PathBuf>,
    pub frontend: Option<PathBuf>,
    pub vm_src: Option<PathBuf>,
    pub target: Option<PathBuf>,
    pub jobs: usize,
    pub json: bool,
    pub self_check: bool,
    pub reuse: bool,
    pub verify: bool,
    pub build_client: bool,
    pub async_reads: Vec<(String, String)>,
    pub app_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StageRecord {
    pub schema: String,
    pub backend: String,
    #[serde(default = "default_profile_str")]
    pub profile: String,
    pub package: String,
    pub package_id: String,
    pub crate_name: String,
    pub manifest_path: String,
    pub bin_name: String,
    pub release: bool,
    pub frontend_seconds: f64,
    pub compile_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShellPackFaceRecord {
    pub id: String,
    pub widget: String,
    pub source: String,
    pub source_sha256: String,
    pub rust: String,
    pub rust_sha256: String,
    pub library_sha256: Option<String>,
    pub fields: usize,
    pub messages: usize,
    pub functions: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShellPackRecord {
    pub schema: String,
    pub backend: String,
    #[serde(default = "default_profile_str")]
    pub profile: String,
    pub shell_dir: String,
    pub crate_dir: String,
    pub crate_name: String,
    pub manifest_path: String,
    #[serde(default)]
    pub client_bin_name: String,
    pub sdk_digest: String,
    pub frontend_digest: String,
    pub compile_seconds: f64,
    pub faces: Vec<ShellPackFaceRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellPackSummary {
    pub ok: bool,
    pub backend: String,
    pub profile: String,
    pub shell_dir: String,
    pub crate_dir: String,
    pub manifest_path: String,
    pub sdk_digest: String,
    pub faces: usize,
    pub verified: bool,
    pub compile_seconds: f64,
    pub verify_seconds: Option<f64>,
    pub client_executable: Option<String>,
    pub client_bytes: Option<u64>,
    pub client_sha256: Option<String>,
    pub client_link_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BuildRecord {
    pub backend: String,
    #[serde(default = "default_profile_str")]
    pub profile: String,
    pub package: String,
    pub frontend_seconds: f64,
    pub compile_seconds: f64,
    pub link_seconds: f64,
    pub executable: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckSummary {
    pub ok: bool,
    pub backend: String,
    pub source: String,
    pub sdk_root: String,
    pub sdk_schema: String,
    pub sdk_digest: String,
    pub target_triple: String,
    pub frontend: String,
    pub vm_src: Option<String>,
    pub zero_fallback_enforced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSummary {
    pub ok: bool,
    pub reused: bool,
    pub backend: String,
    pub profile: String,
    pub source: String,
    pub out: String,
    pub sdk_digest: String,
    pub executable: String,
    pub bytes: u64,
    pub sha256: String,
    pub frontend_seconds: f64,
    pub compile_seconds: f64,
    pub link_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolchainSummary {
    pub ok: bool,
    pub schema: String,
    pub toolchain_dir: String,
    pub sdk_dir: String,
    pub sdk_digest: String,
    pub target_triple: String,
    pub frontend: String,
    pub frontend_sha256: String,
    pub vm_src: Option<String>,
    pub vm_src_files: usize,
}

pub const AACE_HOME_ENV: &str = "AUTO_AACE_HOME";
pub const AACE_NO_AUTO_DISCOVER_ENV: &str = "AUTO_AACE_NO_AUTO_DISCOVER";

pub fn usage() -> &'static str {
    "Usage:\n\
       auto-ui-tool aace-desktop check             <source> --backend <aav|aac|aa2r> [options]\n\
       auto-ui-tool aace-desktop build             <source> --backend <aav|aac|aa2r> --out <dir> [options]\n\
       auto-ui-tool aace-desktop run               <source> --backend <aav|aac|aa2r> [--out <dir>] [--reuse] [--self-check] [options] [-- <app-args>...]\n\
       auto-ui-tool aace-desktop shell-pack        <shell-dir> --backend <aav|aac|aa2r> --out <dir> [--verify] [--build-client] [options]\n\
       auto-ui-tool aace-desktop install-toolchain [--out <dir>] [--sdk <dir>] [--frontend <bin>] [--vm-src <dir>] [--json]\n\
     Options:\n\
       --backend <aav|aac|aa2r>   AACE execution backend (default for check: aac)\n\
       --profile <standard|compact> Host release profile (default: standard; compact = opt-in thin-LTO + abort)\n\
       --out <dir>                Output directory (defaults to ~/.auto/aace for install-toolchain)\n\
       --sdk <dir>                Offline m8.aace-sdk/1 directory (or AUTO_AACE_SDK / AUTO_AACE_SDK_ROOT / AUTO_AACE_HOME)\n\
       --frontend <bin>           AGE ui-frontend executable (or AUTO_AACE_FRONTEND / AUTO_AACE_HOME)\n\
       --vm-src <dir>             AAV VM source dir (required for aav, rejected for aac/aa2r; or AUTO_AACE_VM_SRC)\n\
       --target <dir>             Shared Cargo target directory (or AUTO_AACE_TARGET)\n\
       --jobs <1..8>              Parallel AACE/Cargo workers (default: 4)\n\
       --async-read <Msg>=<fn>    Opt-in non-blocking read-only handler binding (repeatable)\n\
       --reuse                    Reuse an existing verified build in --out when present\n\
       --self-check               Pass --self-check to the built desktop executable\n\
       --verify                   Run offline cargo test on generated aace-shell-pack crate\n\
       --build-client             Build outproc `aace-shell-client` executable for `ui-desktop` (`AUTO_UI_TOOL_BIN`)\n\
       --json                     Emit structured JSON output"
}

pub fn parse_args(args: &[String]) -> Result<AaceDesktopArgs, String> {
    let Some((first, rest)) = args.split_first() else {
        return Err(format!("missing aace-desktop subcommand\n{}", usage()));
    };
    if first == "--help" || first == "-h" || first == "help" {
        return Err(usage().to_owned());
    }
    let action = match first.as_str() {
        "check" => AaceDesktopAction::Check,
        "build" => AaceDesktopAction::Build,
        "run" => AaceDesktopAction::Run,
        "shell-pack" => AaceDesktopAction::ShellPack,
        "install-toolchain" => AaceDesktopAction::InstallToolchain,
        other => {
            return Err(format!(
                "aace.desktop/unknown-subcommand: '{other}' (expected check, build, run, shell-pack, or install-toolchain)\n{}",
                usage()
            ));
        }
    };

    let mut source: Option<PathBuf> = None;
    let mut backend: Option<AaceDesktopBackend> = None;
    let mut profile = AaceHostProfile::Standard;
    let mut out: Option<PathBuf> = None;
    let mut sdk: Option<PathBuf> = None;
    let mut frontend: Option<PathBuf> = None;
    let mut vm_src: Option<PathBuf> = None;
    let mut target: Option<PathBuf> = None;
    let mut jobs: usize = 4;
    let mut json = false;
    let mut self_check = false;
    let mut reuse = false;
    let mut verify = false;
    let mut build_client = false;
    let mut async_reads: Vec<(String, String)> = Vec::new();
    let mut app_args: Vec<String> = Vec::new();

    let mut i = 0usize;
    while i < rest.len() {
        let arg = &rest[i];
        if arg == "--" {
            app_args.extend(rest[i + 1..].iter().cloned());
            break;
        }
        let next_val = |flag: &str, idx: &mut usize| -> Result<String, String> {
            if *idx + 1 >= rest.len() {
                return Err(format!("aace.desktop/missing-value: {flag} requires a value"));
            }
            *idx += 1;
            Ok(rest[*idx].clone())
        };
        match arg.as_str() {
            "--help" | "-h" => return Err(usage().to_owned()),
            "--source" | "--shell-dir" => source = Some(PathBuf::from(next_val(arg, &mut i)?)),
            "--backend" => backend = Some(AaceDesktopBackend::parse(&next_val("--backend", &mut i)?)?),
            "--profile" => profile = AaceHostProfile::parse(&next_val("--profile", &mut i)?)?,
            "--out" => out = Some(PathBuf::from(next_val("--out", &mut i)?)),
            "--sdk" => sdk = Some(PathBuf::from(next_val("--sdk", &mut i)?)),
            "--frontend" => frontend = Some(PathBuf::from(next_val("--frontend", &mut i)?)),
            "--vm-src" => vm_src = Some(PathBuf::from(next_val("--vm-src", &mut i)?)),
            "--target" => target = Some(PathBuf::from(next_val("--target", &mut i)?)),
            "--async-read" => {
                let raw = next_val("--async-read", &mut i)?;
                let Some((msg_name, fn_name)) = raw.split_once('=') else {
                    return Err(format!(
                        "aace.desktop/invalid-async-read: '{raw}' (expected <Msg>=<fn>)"
                    ));
                };
                if msg_name.is_empty() || fn_name.is_empty() {
                    return Err(format!(
                        "aace.desktop/invalid-async-read: '{raw}' (expected <Msg>=<fn>)"
                    ));
                }
                async_reads.push((msg_name.to_owned(), fn_name.to_owned()));
            }
            "--jobs" => {
                let raw = next_val("--jobs", &mut i)?;
                let parsed: usize = raw.parse().map_err(|_| {
                    format!("aace.desktop/invalid-jobs: '{raw}' (expected integer 1..=8)")
                })?;
                if !(1..=8).contains(&parsed) {
                    return Err(format!(
                        "aace.desktop/invalid-jobs: {parsed} out of range 1..=8"
                    ));
                }
                jobs = parsed;
            }
            "--json" => json = true,
            "--self-check" => self_check = true,
            "--reuse" => reuse = true,
            "--verify" => verify = true,
            "--build-client" => build_client = true,
            other if other.starts_with('-') => {
                return Err(format!("aace.desktop/unknown-flag: '{other}'"));
            }
            positional => {
                if source.is_none() {
                    source = Some(PathBuf::from(positional));
                } else {
                    return Err(format!(
                        "aace.desktop/unexpected-arg: '{positional}' (use -- to forward args to app)"
                    ));
                }
            }
        }
        i += 1;
    }

    let source = if action == AaceDesktopAction::InstallToolchain {
        source.unwrap_or_default()
    } else {
        source.ok_or_else(|| {
            "aace.desktop/missing-source: provide <source> directory or .at file".to_owned()
        })?
    };
    let backend = match (action, backend) {
        (_, Some(b)) => b,
        (AaceDesktopAction::Check | AaceDesktopAction::InstallToolchain, None) => {
            AaceDesktopBackend::Aac
        }
        (_, None) => {
            return Err(
                "aace.desktop/missing-backend: --backend <aav|aac|aa2r> is required".to_owned(),
            );
        }
    };
    if matches!(action, AaceDesktopAction::Build | AaceDesktopAction::ShellPack) && out.is_none() {
        return Err("aace.desktop/missing-out: --out <dir> is required".to_owned());
    }
    // Enforce zero-fallback contract right at argument parsing when --vm-src is explicit.
    if action != AaceDesktopAction::InstallToolchain && !backend.requires_vm_src() && vm_src.is_some()
    {
        return Err(format!(
            "aace.desktop/zero-fallback: --vm-src is forbidden with --backend {} (native Release paths cannot link AAV)",
            backend.as_str()
        ));
    }

    Ok(AaceDesktopArgs {
        action,
        source,
        backend,
        profile,
        out,
        sdk,
        frontend,
        vm_src,
        target,
        jobs,
        json,
        self_check,
        reuse,
        verify,
        build_client,
        async_reads,
        app_args,
    })
}

fn find_ui_root() -> Result<PathBuf, String> {
    let is_ui_root = |p: &Path| {
        p.join("crates/auto-ui-runtime/Cargo.toml").is_file()
            || p.join("scripts/aace_app.py").is_file()
    };
    // 1. Explicit override for relocatable deployments.
    if let Ok(raw) = std::env::var("AUTO_UI_ROOT") {
        let p = PathBuf::from(raw);
        if is_ui_root(&p) {
            return Ok(p);
        }
    }
    // 2. Compile-time crate root (works directly in workspace and worktrees).
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(ui_root) = manifest_dir.parent().and_then(|p| p.parent()) {
        if is_ui_root(ui_root) {
            return Ok(ui_root.to_path_buf());
        }
    }
    // 3. Walk ancestors of current executable.
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            if is_ui_root(anc) {
                return Ok(anc.to_path_buf());
            }
        }
    }
    Err("aace.desktop/missing-ui-root: unable to locate auto-ui workspace root (set AUTO_UI_ROOT)".to_owned())
}

fn discover_plan_artifacts(ui_root: &Path) -> Option<PathBuf> {
    for anc in ui_root.ancestors() {
        let cand = anc.join("plan-artifacts");
        if cand.is_dir() {
            return Some(cand);
        }
    }
    None
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var(key)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn auto_discover_disabled() -> bool {
    std::env::var(AACE_NO_AUTO_DISCOVER_ENV)
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes"))
        .unwrap_or(false)
}

/// Default user-level AACE toolchain directory (`~/.auto/aace`).
pub fn default_user_toolchain_dir() -> Option<PathBuf> {
    if let Some(home) = env_path(AACE_HOME_ENV) {
        return Some(home);
    }
    dirs::home_dir().map(|h| h.join(".auto").join("aace"))
}

fn toolchain_search_homes(ui_root: Option<&Path>) -> Vec<PathBuf> {
    let mut homes = Vec::new();
    if let Some(h) = env_path(AACE_HOME_ENV) {
        homes.push(h);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            homes.push(exe_dir.join("aace-toolchain"));
            homes.push(exe_dir.to_path_buf());
            if let Some(parent) = exe_dir.parent() {
                homes.push(parent.join("share").join("auto-ui").join("aace"));
                homes.push(parent.join("libexec").join("auto-ui").join("aace"));
            }
        }
    }
    if let Some(h) = dirs::home_dir() {
        homes.push(h.join(".auto").join("aace"));
    }
    if let Some(xdg) = env_path("XDG_DATA_HOME") {
        homes.push(xdg.join("auto-stack").join("aace"));
    }
    if let Some(root) = ui_root {
        homes.push(root.join("target").join("aace-toolchain"));
        if let Some(ws) = root.parent() {
            homes.push(ws.join("target").join("aace-toolchain"));
        }
    }
    homes
}

/// Unified AACE SDK (`m8.aace-sdk/1`) discovery used by both `aace-desktop` and `run_vm`.
///
/// Priority:
/// 1. Explicit `--sdk`
/// 2. `AUTO_AACE_SDK` or `AUTO_AACE_SDK_ROOT`
/// 3. Standard toolchain homes (`AUTO_AACE_HOME`, colocated with `auto-ui-tool`, `~/.auto/aace`,
///    `$XDG_DATA_HOME/auto-stack/aace`, `<workspace>/target/aace-toolchain`)
/// 4. Legacy Spark dev `plan-artifacts/plan-1526/sdk-v1` fallback
pub fn discover_sdk_root(explicit: Option<&Path>, ui_root: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Some(p) = env_path("AUTO_AACE_SDK").or_else(|| env_path("AUTO_AACE_SDK_ROOT")) {
        return Some(p);
    }
    if auto_discover_disabled() {
        return None;
    }
    let resolved_ui = ui_root.map(PathBuf::from).or_else(|| find_ui_root().ok());
    for home in toolchain_search_homes(resolved_ui.as_deref()) {
        for cand in [home.join("sdk"), home.join("aace-sdk"), home.clone()] {
            if cand.join("sdk-manifest.json").is_file() {
                return Some(cand);
            }
        }
    }
    if let Some(ref root) = resolved_ui {
        if let Some(pa) = discover_plan_artifacts(root) {
            let cand = pa.join("plan-1526/sdk-v1");
            if cand.join("sdk-manifest.json").is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Unified AGE `ui-frontend` discovery used by both `aace-desktop` and `run_vm`.
pub fn discover_frontend(
    explicit: Option<&Path>,
    sdk_root: Option<&Path>,
    ui_root: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Some(p) = env_path("AUTO_AACE_FRONTEND") {
        return Some(p);
    }
    if auto_discover_disabled() {
        return None;
    }
    let names: &[&str] = if cfg!(windows) {
        &["ui-frontend.exe", "ui-frontend"]
    } else {
        &["ui-frontend", "ui-frontend.exe"]
    };
    if let Some(sdk) = sdk_root {
        for base in [Some(sdk.join("bin")), sdk.parent().map(|p| p.join("bin"))]
            .into_iter()
            .flatten()
        {
            for name in names {
                let cand = base.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    let resolved_ui = ui_root.map(PathBuf::from).or_else(|| find_ui_root().ok());
    for home in toolchain_search_homes(resolved_ui.as_deref()) {
        for base in [home.join("bin"), home.clone()] {
            for name in names {
                let cand = base.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    if let Some(ref root) = resolved_ui {
        if let Some(pa) = discover_plan_artifacts(root) {
            for rel in [
                "aace-spark/ui-frontend/bin/ui-frontend",
                "aace-spark/ui-frontend/bin/ui-frontend.exe",
            ] {
                let cand = pa.join(rel);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn is_vm_src_dir(cand: &Path) -> bool {
    cand.join("exec.rs").is_file()
        || cand.join("vm.rs").is_file()
        || cand.join("lib.rs").is_file()
}

/// Unified AAV `vm-src` discovery (strictly for `aav` backend only).
pub fn discover_vm_src(
    explicit: Option<&Path>,
    sdk_root: Option<&Path>,
    ui_root: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Some(p) = env_path("AUTO_AACE_VM_SRC") {
        return Some(p);
    }
    if auto_discover_disabled() {
        return None;
    }
    if let Some(sdk) = sdk_root {
        for cand in [Some(sdk.join("vm-src")), sdk.parent().map(|p| p.join("vm-src"))]
            .into_iter()
            .flatten()
        {
            if is_vm_src_dir(&cand) {
                return Some(cand);
            }
        }
    }
    let resolved_ui = ui_root.map(PathBuf::from).or_else(|| find_ui_root().ok());
    for home in toolchain_search_homes(resolved_ui.as_deref()) {
        for cand in [home.join("vm-src"), home.join("aace-vm-src")] {
            if is_vm_src_dir(&cand) {
                return Some(cand);
            }
        }
    }
    if let Some(ref root) = resolved_ui {
        if let Some(pa) = discover_plan_artifacts(root) {
            let cand = pa.join("aace-spark/aav-ui/workspace/aav_ui_recovered/src");
            if cand.is_dir() {
                return Some(cand);
            }
        }
    }
    None
}

fn resolve_sdk(explicit: Option<&Path>, ui_root: &Path) -> Result<ValidatedAaceSdk, String> {
    let sdk_path = discover_sdk_root(explicit, Some(ui_root)).ok_or_else(|| {
        "aace.desktop/missing-sdk: pass --sdk <dir>, set AUTO_AACE_SDK / AUTO_AACE_HOME, or install ~/.auto/aace (run `auto-ui-tool aace-desktop install-toolchain`)".to_owned()
    })?;
    validate_sdk_manifest(&sdk_path)
        .map_err(|err| format!("aace.desktop/sdk-invalid: {err}"))
}

fn resolve_frontend(
    explicit: Option<&Path>,
    sdk_root: Option<&Path>,
    ui_root: &Path,
) -> Result<PathBuf, String> {
    let path = discover_frontend(explicit, sdk_root, Some(ui_root)).ok_or_else(|| {
        "aace.desktop/missing-frontend: pass --frontend <bin>, set AUTO_AACE_FRONTEND / AUTO_AACE_HOME, or install ~/.auto/aace"
            .to_owned()
    })?;
    if !path.is_file() {
        return Err(format!(
            "aace.desktop/missing-frontend: frontend binary not found at {}",
            path.display()
        ));
    }
    Ok(path)
}

fn resolve_vm_src(
    backend: AaceDesktopBackend,
    explicit: Option<&Path>,
    sdk_root: Option<&Path>,
    ui_root: &Path,
) -> Result<Option<PathBuf>, String> {
    if !backend.requires_vm_src() {
        if explicit.is_some() {
            return Err(format!(
                "aace.desktop/zero-fallback: --vm-src is forbidden with --backend {}",
                backend.as_str()
            ));
        }
        return Ok(None);
    }
    let path = discover_vm_src(explicit, sdk_root, Some(ui_root)).ok_or_else(|| {
        "aace.desktop/missing-vm-src: --backend aav requires --vm-src <dir>, AUTO_AACE_VM_SRC, or ~/.auto/aace/vm-src"
            .to_owned()
    })?;
    if !path.is_dir() {
        return Err(format!(
            "aace.desktop/missing-vm-src: vm-src directory not found at {}",
            path.display()
        ));
    }
    Ok(Some(path))
}

fn resolve_target(explicit: Option<&Path>, ui_root: &Path, out: &Path) -> PathBuf {
    explicit
        .map(PathBuf::from)
        .or_else(|| env_path("AUTO_AACE_TARGET"))
        .or_else(|| {
            let pa = discover_plan_artifacts(ui_root)?;
            let cand = pa.join("aace-spark/target-desktop");
            cand.is_dir().then_some(cand)
        })
        .unwrap_or_else(|| out.join("target"))
}

fn resolve_source(source: &Path) -> Result<PathBuf, String> {
    let abs = if source.is_absolute() {
        source.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("aace.desktop/cwd: {e}"))?
            .join(source)
    };
    if !abs.exists() {
        return Err(format!(
            "aace.desktop/missing-source: source path does not exist: {}",
            abs.display()
        ));
    }
    Ok(abs)
}

/// Verify that `out/build.json` matches the requested backend and that the
/// produced native executable exists on disk with an untampered SHA-256 hash.
pub fn verify_build_record(out: &Path, expected_backend: AaceDesktopBackend) -> Result<BuildRecord, String> {
    let record_path = out.join("build.json");
    let raw = std::fs::read_to_string(&record_path).map_err(|e| {
        format!(
            "aace.desktop/missing-provenance: failed to read {}: {e}",
            record_path.display()
        )
    })?;
    let record: BuildRecord = serde_json::from_str(&raw).map_err(|e| {
        format!(
            "aace.desktop/invalid-provenance: malformed {}: {e}",
            record_path.display()
        )
    })?;
    if record.backend != expected_backend.as_str() {
        return Err(format!(
            "aace.desktop/backend-mismatch: build.json recorded backend '{}' but '{}' was requested",
            record.backend,
            expected_backend.as_str()
        ));
    }
    let exe = Path::new(&record.executable);
    if !exe.is_file() {
        return Err(format!(
            "aace.desktop/missing-executable: {} does not exist",
            exe.display()
        ));
    }
    let (actual_sha, actual_bytes) = sha256_file_hex(exe)
        .map_err(|e| format!("aace.desktop/hash-error: {e}"))?;
    if actual_sha != record.sha256 || actual_bytes != record.bytes {
        return Err(format!(
            "aace.desktop/provenance-tampered: {} sha256/size mismatch (expected {} / {}, got {} / {})",
            exe.display(),
            record.sha256,
            record.bytes,
            actual_sha,
            actual_bytes
        ));
    }
    Ok(record)
}

/// Verify `out/shell-pack-build.json`, all 5 faces, and every recorded SHA-256 on disk.
pub fn verify_shell_pack_record(
    out: &Path,
    expected_backend: AaceDesktopBackend,
) -> Result<ShellPackRecord, String> {
    let record_path = out.join("shell-pack-build.json");
    let raw = std::fs::read_to_string(&record_path).map_err(|e| {
        format!(
            "aace.desktop/missing-shell-pack-provenance: failed to read {}: {e}",
            record_path.display()
        )
    })?;
    let record: ShellPackRecord = serde_json::from_str(&raw).map_err(|e| {
        format!(
            "aace.desktop/invalid-shell-pack-provenance: malformed {}: {e}",
            record_path.display()
        )
    })?;
    if record.schema != "aace.shell-pack/1" {
        return Err(format!(
            "aace.desktop/invalid-shell-pack-schema: expected 'aace.shell-pack/1', got '{}'",
            record.schema
        ));
    }
    if record.backend != expected_backend.as_str() {
        return Err(format!(
            "aace.desktop/backend-mismatch: shell-pack recorded '{}' but '{}' was requested",
            record.backend,
            expected_backend.as_str()
        ));
    }
    if record.faces.len() != 5 {
        return Err(format!(
            "aace.desktop/incomplete-shell-pack: expected 5 faces, got {}",
            record.faces.len()
        ));
    }
    if !Path::new(&record.manifest_path).is_file() {
        return Err(format!(
            "aace.desktop/missing-shell-pack-manifest: {} not found",
            record.manifest_path
        ));
    }
    for face in &record.faces {
        let (src_sha, _) = sha256_file_hex(Path::new(&face.source)).map_err(|e| {
            format!("aace.desktop/hash-error: face {} source: {e}", face.id)
        })?;
        if src_sha != face.source_sha256 {
            return Err(format!(
                "aace.desktop/provenance-tampered: face {} source sha256 mismatch",
                face.id
            ));
        }
        let (rs_sha, _) = sha256_file_hex(Path::new(&face.rust)).map_err(|e| {
            format!("aace.desktop/hash-error: face {} rust: {e}", face.id)
        })?;
        if rs_sha != face.rust_sha256 {
            return Err(format!(
                "aace.desktop/provenance-tampered: face {} rust sha256 mismatch",
                face.id
            ));
        }
        if expected_backend == AaceDesktopBackend::Aac {
            let Some(expected_lib_sha) = face.library_sha256.as_deref() else {
                return Err(format!(
                    "aace.desktop/missing-aac-library: face {} has no library_sha256",
                    face.id
                ));
            };
            let lib_path = out.join("lib").join(format!("libface_{}.a", face.id));
            let (actual_lib_sha, _) = sha256_file_hex(&lib_path).map_err(|e| {
                format!("aace.desktop/missing-aac-library: {}: {e}", lib_path.display())
            })?;
            if actual_lib_sha != expected_lib_sha {
                return Err(format!(
                    "aace.desktop/provenance-tampered: face {} library sha256 mismatch",
                    face.id
                ));
            }
        }
    }
    Ok(record)
}

fn execute_build(
    args: &AaceDesktopArgs,
    ui_root: &Path,
    sdk: &ValidatedAaceSdk,
    frontend: &Path,
    vm_src: Option<&Path>,
    source: &Path,
    out: &Path,
) -> Result<BuildSummary, String> {
    if args.reuse {
        if let Ok(rec) = verify_build_record(out, args.backend) {
            if rec.profile == args.profile.as_str() {
                return Ok(BuildSummary {
                    ok: true,
                    reused: true,
                    backend: rec.backend,
                    profile: rec.profile,
                    source: source.display().to_string(),
                    out: out.display().to_string(),
                    sdk_digest: sdk.manifest.sdk_digest.clone(),
                    executable: rec.executable,
                    bytes: rec.bytes,
                    sha256: rec.sha256,
                    frontend_seconds: rec.frontend_seconds,
                    compile_seconds: rec.compile_seconds,
                    link_seconds: rec.link_seconds,
                });
            }
        }
    }

    if out.exists() {
        std::fs::remove_dir_all(out).map_err(|e| {
            format!(
                "aace.desktop/clean-out: failed to clear {}: {e}",
                out.display()
            )
        })?;
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("aace.desktop/mkdir-out: {e}"))?;
    }

    let target = resolve_target(args.target.as_deref(), ui_root, out);

    // Stage 1: Prefer the native Rust pipeline (zero Python!) unless AUTO_AACE_DRIVER=python.
    let force_python = std::env::var("AUTO_AACE_DRIVER")
        .map(|v| v.eq_ignore_ascii_case("python"))
        .unwrap_or(false);
    let native_stage = if !force_python {
        crate::aace_pipeline::try_stage_desktop_native(
            ui_root,
            source,
            args.backend,
            args.profile,
            sdk,
            frontend,
            vm_src,
            out,
            args.jobs,
            &args.async_reads,
        )?
    } else {
        None
    };

    let stage: StageRecord = if let Some(st) = native_stage {
        st
    } else {
        let script = ui_root.join("scripts/aace_app.py");
        let python = std::env::var("AUTO_AACE_PYTHON").unwrap_or_else(|_| "python3".to_owned());

        // Fallback to legacy Python stager for Store packages during incremental cutover.
        let mut cmd = Command::new(&python);
        cmd.arg(&script)
            .arg("--source")
            .arg(source)
            .arg("--backend")
            .arg(args.backend.as_str())
            .arg("--out")
            .arg(out)
            .arg("--frontend")
            .arg(frontend)
            .arg("--sdk")
            .arg(&sdk.sdk_root)
            .arg("--target")
            .arg(&target)
            .arg("--jobs")
            .arg(args.jobs.to_string())
            .arg("--profile")
            .arg(args.profile.as_str())
            .arg("--stage-only");
        if let Some(vm) = vm_src {
            cmd.arg("--vm-src").arg(vm);
        }
        for (msg_name, fn_name) in &args.async_reads {
            cmd.arg("--async-read").arg(format!("{msg_name}={fn_name}"));
        }
        if cfg!(target_os = "linux")
            && std::env::var_os("AUTO_UI_LINUX_X11").is_none()
            && std::env::var_os("WAYLAND_DISPLAY").is_none()
        {
            cmd.env("AUTO_UI_LINUX_X11", "1");
        }

        let output = cmd.output().map_err(|e| {
            format!(
                "aace.desktop/spawn-stager: failed to invoke {python} {}: {e}",
                script.display()
            )
        })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(format!(
                "aace.desktop/stage-failed: backend={} exit={:?}\nstdout:\n{}\nstderr:\n{}",
                args.backend.as_str(),
                output.status.code(),
                stdout.trim(),
                stderr.trim()
            ));
        }

        let stage_path = out.join("stage.json");
        let stage_raw = std::fs::read_to_string(&stage_path).map_err(|e| {
            format!(
                "aace.desktop/missing-stage: failed to read {}: {e}",
                stage_path.display()
            )
        })?;
        serde_json::from_str(&stage_raw).map_err(|e| {
            format!(
                "aace.desktop/invalid-stage: malformed {}: {e}",
                stage_path.display()
            )
        })?
    };
    if stage.schema != "aace.desktop.stage/1" || stage.backend != args.backend.as_str() {
        return Err(format!(
            "aace.desktop/stage-mismatch: schema={} backend={} (expected {})",
            stage.schema,
            stage.backend,
            args.backend.as_str()
        ));
    }

    let link_start = std::time::Instant::now();
    let mut cargo = Command::new("cargo");
    cargo
        .arg("build")
        .arg("--offline")
        .arg("--jobs")
        .arg(args.jobs.to_string())
        .arg("--manifest-path")
        .arg(&stage.manifest_path)
        .arg("--target-dir")
        .arg(&target);
    let profile_dir = if stage.release && stage.profile == "compact" {
        cargo.arg("--profile").arg("compact");
        "compact"
    } else if stage.release {
        cargo.arg("--release");
        "release"
    } else {
        "debug"
    };
    let cargo_out = cargo
        .output()
        .map_err(|e| format!("aace.desktop/spawn-cargo: {e}"))?;
    let log_path = out.join("project/cargo-build.log");
    let mut log_bytes = cargo_out.stdout;
    log_bytes.extend_from_slice(&cargo_out.stderr);
    let _ = std::fs::write(&log_path, &log_bytes);
    if !cargo_out.status.success() {
        return Err(format!(
            "aace.desktop/cargo-link-failed: backend={} exit={:?}, see {}",
            args.backend.as_str(),
            cargo_out.status.code(),
            log_path.display()
        ));
    }
    let built_exe = target.join(profile_dir).join(&stage.bin_name);
    if !built_exe.is_file() {
        return Err(format!(
            "aace.desktop/missing-linked-exe: expected {}",
            built_exe.display()
        ));
    }
    let bin_dir = out.join("bin");
    std::fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("aace.desktop/mkdir-bin: {e}"))?;
    let suffix = if cfg!(windows) { ".exe" } else { "" };
    let dest_exe = bin_dir.join(format!("{}{}", stage.package_id, suffix));
    std::fs::copy(&built_exe, &dest_exe).map_err(|e| {
        format!(
            "aace.desktop/install-exe: failed to copy {} to {}: {e}",
            built_exe.display(),
            dest_exe.display()
        )
    })?;
    let link_seconds = link_start.elapsed().as_secs_f64();
    let (sha, bytes) = sha256_file_hex(&dest_exe)
        .map_err(|e| format!("aace.desktop/hash-error: {e}"))?;

    let build_record = BuildRecord {
        backend: args.backend.as_str().to_owned(),
        profile: stage.profile,
        package: stage.package,
        frontend_seconds: stage.frontend_seconds,
        compile_seconds: stage.compile_seconds,
        link_seconds,
        executable: dest_exe.display().to_string(),
        bytes,
        sha256: sha,
    };
    let build_json = serde_json::to_string_pretty(&build_record)
        .map_err(|e| format!("aace.desktop/serialize-build-json: {e}"))?;
    std::fs::write(out.join("build.json"), format!("{build_json}\n"))
        .map_err(|e| format!("aace.desktop/write-build-json: {e}"))?;

    let rec = verify_build_record(out, args.backend)?;
    Ok(BuildSummary {
        ok: true,
        reused: false,
        backend: rec.backend,
        profile: rec.profile,
        source: source.display().to_string(),
        out: out.display().to_string(),
        sdk_digest: sdk.manifest.sdk_digest.clone(),
        executable: rec.executable,
        bytes: rec.bytes,
        sha256: rec.sha256,
        frontend_seconds: rec.frontend_seconds,
        compile_seconds: rec.compile_seconds,
        link_seconds: rec.link_seconds,
    })
}

fn execute_shell_pack(
    args: &AaceDesktopArgs,
    ui_root: &Path,
    sdk: &ValidatedAaceSdk,
    frontend: &Path,
    vm_src: Option<&Path>,
    shell_dir: &Path,
    out: &Path,
) -> Result<ShellPackSummary, String> {
    if !shell_dir.is_dir() {
        return Err(format!(
            "aace.desktop/invalid-shell-dir: {} is not a directory",
            shell_dir.display()
        ));
    }
    let target = resolve_target(args.target.as_deref(), ui_root, out);
    let force_python = std::env::var("AUTO_AACE_DRIVER")
        .map(|v| v.eq_ignore_ascii_case("python"))
        .unwrap_or(false);
    if !force_python {
        crate::aace_pipeline::shell_pack::generate_shell_pack_native(
            ui_root,
            shell_dir,
            args.backend,
            args.profile,
            out,
            frontend,
            sdk,
            vm_src,
            args.jobs,
        )?;
    } else {
        let script = ui_root.join("scripts/aace_shell_pack.py");
        let python = std::env::var("AUTO_AACE_PYTHON").unwrap_or_else(|_| "python3".to_owned());

        let mut cmd = Command::new(&python);
        cmd.arg(&script)
            .arg("--shell-dir")
            .arg(shell_dir)
            .arg("--backend")
            .arg(args.backend.as_str())
            .arg("--out")
            .arg(out)
            .arg("--frontend")
            .arg(frontend)
            .arg("--sdk")
            .arg(&sdk.sdk_root)
            .arg("--target")
            .arg(&target)
            .arg("--jobs")
            .arg(args.jobs.to_string())
            .arg("--profile")
            .arg(args.profile.as_str());
        if let Some(vm) = vm_src {
            cmd.arg("--vm-src").arg(vm);
        }
        if cfg!(target_os = "linux")
            && std::env::var_os("AUTO_UI_LINUX_X11").is_none()
            && std::env::var_os("WAYLAND_DISPLAY").is_none()
        {
            cmd.env("AUTO_UI_LINUX_X11", "1");
        }

        let output = cmd.output().map_err(|e| {
            format!(
                "aace.desktop/spawn-shell-pack: failed to invoke {python} {}: {e}",
                script.display()
            )
        })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(format!(
                "aace.desktop/shell-pack-failed: backend={} exit={:?}\nstdout:\n{}\nstderr:\n{}",
                args.backend.as_str(),
                output.status.code(),
                stdout.trim(),
                stderr.trim()
            ));
        }
    }

    let rec = verify_shell_pack_record(out, args.backend)?;
    let mut verify_seconds = None;
    if args.verify {
        let t0 = std::time::Instant::now();
        let test_out = Command::new("cargo")
            .arg("test")
            .arg("--offline")
            .arg("--release")
            .arg("--jobs")
            .arg(args.jobs.to_string())
            .arg("--manifest-path")
            .arg(&rec.manifest_path)
            .arg("--target-dir")
            .arg(&target)
            .output()
            .map_err(|e| format!("aace.desktop/spawn-cargo-test: {e}"))?;
        let log_path = out.join("shell-pack-test.log");
        let mut log_bytes = test_out.stdout;
        log_bytes.extend_from_slice(&test_out.stderr);
        let _ = std::fs::write(&log_path, &log_bytes);
        if !test_out.status.success() {
            return Err(format!(
                "aace.desktop/shell-pack-verify-failed: backend={} exit={:?}, see {}",
                args.backend.as_str(),
                test_out.status.code(),
                log_path.display()
            ));
        }
        verify_seconds = Some(t0.elapsed().as_secs_f64());
    }

    let mut client_executable = None;
    let mut client_bytes = None;
    let mut client_sha256 = None;
    let mut client_link_seconds = None;
    if args.build_client {
        let t0 = std::time::Instant::now();
        let mut build_cmd = Command::new("cargo");
        build_cmd
            .arg("build")
            .arg("--offline")
            .arg("--jobs")
            .arg(args.jobs.to_string())
            .arg("--bin")
            .arg("aace-shell-client")
            .arg("--manifest-path")
            .arg(&rec.manifest_path)
            .arg("--target-dir")
            .arg(&target);
        let profile_dir = if args.profile == AaceHostProfile::Compact {
            build_cmd.arg("--profile").arg("compact");
            "compact"
        } else {
            build_cmd.arg("--release");
            "release"
        };
        let build_out = build_cmd
            .output()
            .map_err(|e| format!("aace.desktop/spawn-cargo-client: {e}"))?;
        let log_path = out.join("shell-pack-client-build.log");
        let mut log_bytes = build_out.stdout;
        log_bytes.extend_from_slice(&build_out.stderr);
        let _ = std::fs::write(&log_path, &log_bytes);
        if !build_out.status.success() {
            return Err(format!(
                "aace.desktop/shell-pack-client-failed: backend={} exit={:?}, see {}",
                args.backend.as_str(),
                build_out.status.code(),
                log_path.display()
            ));
        }
        let bin_name = if rec.client_bin_name.is_empty() {
            if cfg!(windows) {
                "aace-shell-client.exe".to_owned()
            } else {
                "aace-shell-client".to_owned()
            }
        } else {
            rec.client_bin_name.clone()
        };
        let built = target.join(profile_dir).join(&bin_name);
        if !built.is_file() {
            return Err(format!(
                "aace.desktop/missing-shell-client: expected {}",
                built.display()
            ));
        }
        let bin_dir = out.join("bin");
        std::fs::create_dir_all(&bin_dir)
            .map_err(|e| format!("aace.desktop/mkdir-bin: {e}"))?;
        let dest = bin_dir.join(&bin_name);
        std::fs::copy(&built, &dest).map_err(|e| {
            format!(
                "aace.desktop/install-shell-client: failed to copy {} to {}: {e}",
                built.display(),
                dest.display()
            )
        })?;
        let (sha, bytes) = sha256_file_hex(&dest)
            .map_err(|e| format!("aace.desktop/hash-error: {e}"))?;
        client_link_seconds = Some(t0.elapsed().as_secs_f64());
        client_executable = Some(dest.display().to_string());
        client_bytes = Some(bytes);
        client_sha256 = Some(sha);
    }

    Ok(ShellPackSummary {
        ok: true,
        backend: rec.backend,
        profile: rec.profile,
        shell_dir: rec.shell_dir,
        crate_dir: rec.crate_dir,
        manifest_path: rec.manifest_path,
        sdk_digest: rec.sdk_digest,
        faces: rec.faces.len(),
        verified: args.verify,
        compile_seconds: rec.compile_seconds,
        verify_seconds,
        client_executable,
        client_bytes,
        client_sha256,
        client_link_seconds,
    })
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("aace.toolchain/mkdir {}: {e}", dst.display()))?;
    let mut count = 0usize;
    let entries = std::fs::read_dir(src)
        .map_err(|e| format!("aace.toolchain/readdir {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("aace.toolchain/dirent: {e}"))?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        let ft = entry
            .file_type()
            .map_err(|e| format!("aace.toolchain/filetype {}: {e}", sp.display()))?;
        if ft.is_dir() {
            count += copy_dir_recursive(&sp, &dp)?;
        } else if ft.is_file() {
            std::fs::copy(&sp, &dp).map_err(|e| {
                format!("aace.toolchain/copy {} -> {}: {e}", sp.display(), dp.display())
            })?;
            let perms = std::fs::metadata(&sp)
                .map_err(|e| format!("aace.toolchain/meta {}: {e}", sp.display()))?
                .permissions();
            let _ = std::fs::set_permissions(&dp, perms);
            count += 1;
        }
    }
    Ok(count)
}

/// Package and verify the offline AACE toolchain (`m8.aace-sdk/1`, AGE `ui-frontend`,
/// and AAV `vm-src`) into a self-contained directory (`~/.auto/aace` by default).
pub fn execute_install_toolchain(
    ui_root: &Path,
    out_dir: &Path,
    sdk: &ValidatedAaceSdk,
    frontend: &Path,
    vm_src: Option<&Path>,
) -> Result<ToolchainSummary, String> {
    let dest_root = if out_dir.is_absolute() {
        out_dir.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("aace.toolchain/cwd: {e}"))?
            .join(out_dir)
    };
    let dest_sdk = dest_root.join("sdk");
    let dest_bin = dest_root.join("bin");
    let dest_vm = dest_root.join("vm-src");

    // Avoid self-copy if source and destination already resolve to the same directory.
    let same_path = |a: &Path, b: &Path| {
        std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
            && std::fs::canonicalize(a).is_ok()
    };

    std::fs::create_dir_all(&dest_bin)
        .map_err(|e| format!("aace.toolchain/mkdir-bin {}: {e}", dest_bin.display()))?;

    if !same_path(&sdk.sdk_root, &dest_sdk) {
        if dest_sdk.exists() {
            std::fs::remove_dir_all(&dest_sdk)
                .map_err(|e| format!("aace.toolchain/clean-sdk {}: {e}", dest_sdk.display()))?;
        }
        copy_dir_recursive(&sdk.sdk_root, &dest_sdk)?;
    }

    let fe_name = if cfg!(windows) {
        "ui-frontend.exe"
    } else {
        "ui-frontend"
    };
    let dest_fe = dest_bin.join(fe_name);
    if !same_path(frontend, &dest_fe) {
        std::fs::copy(frontend, &dest_fe).map_err(|e| {
            format!(
                "aace.toolchain/copy-frontend {} -> {}: {e}",
                frontend.display(),
                dest_fe.display()
            )
        })?;
        if let Ok(meta) = std::fs::metadata(frontend) {
            let _ = std::fs::set_permissions(&dest_fe, meta.permissions());
        }
    }

    let mut vm_files = 0usize;
    let installed_vm = if let Some(vsrc) = vm_src {
        if !same_path(vsrc, &dest_vm) {
            if dest_vm.exists() {
                std::fs::remove_dir_all(&dest_vm)
                    .map_err(|e| format!("aace.toolchain/clean-vm {}: {e}", dest_vm.display()))?;
            }
            vm_files = copy_dir_recursive(vsrc, &dest_vm)?;
        } else {
            vm_files = std::fs::read_dir(&dest_vm)
                .map(|rd| rd.flatten().count())
                .unwrap_or(0);
        }
        Some(dest_vm.display().to_string())
    } else {
        let _ = ui_root;
        None
    };

    // Re-validate the installed SDK copy in-place to prove zero corruption.
    let revalidated = validate_sdk_manifest(&dest_sdk)
        .map_err(|e| format!("aace.toolchain/revalidate-sdk {}: {e}", dest_sdk.display()))?;
    if revalidated.manifest.sdk_digest != sdk.manifest.sdk_digest {
        return Err("aace.toolchain/sdk-digest-mismatch-after-install".to_owned());
    }
    let (fe_sha, _) = sha256_file_hex(&dest_fe)
        .map_err(|e| format!("aace.toolchain/hash-frontend: {e}"))?;

    let summary = ToolchainSummary {
        ok: true,
        schema: "aace.toolchain/1".to_owned(),
        toolchain_dir: dest_root.display().to_string(),
        sdk_dir: dest_sdk.display().to_string(),
        sdk_digest: revalidated.manifest.sdk_digest,
        target_triple: revalidated.manifest.target_triple,
        frontend: dest_fe.display().to_string(),
        frontend_sha256: fe_sha,
        vm_src: installed_vm,
        vm_src_files: vm_files,
    };
    let manifest_text = serde_json::to_string_pretty(&summary)
        .map_err(|e| format!("aace.toolchain/serialize: {e}"))?;
    std::fs::write(dest_root.join("toolchain.json"), format!("{manifest_text}\n"))
        .map_err(|e| format!("aace.toolchain/write-manifest: {e}"))?;
    Ok(summary)
}

/// Build (with content-addressed cache reuse) and execute an unmodified AutoUI
/// entry through the pure-Rust AACE desktop pipeline (zero Python, zero RACE).
///
/// Called by `run_vm::execute_aace_desktop_entry` for `AUTO_UI_IMPL=auto` (now default)
/// across `ace` (AAV), `ac` (AAC), and `a2r` (AA2R).
pub fn execute_native_cached_entry(
    entry: &Path,
    backend: AaceDesktopBackend,
    sdk: &ValidatedAaceSdk,
    cache_dir: &Path,
    self_check: bool,
) -> Result<(BuildSummary, String), String> {
    let ui_root = find_ui_root()?;
    let frontend = resolve_frontend(None, Some(&sdk.sdk_root), &ui_root)?;
    let vm_src = resolve_vm_src(backend, None, Some(&sdk.sdk_root), &ui_root)?;

    // Resolve project root when `entry` is `<project>/src/front/*.at` with a parent `pac.at`.
    let source = {
        let mut chosen = entry.to_path_buf();
        if entry.is_file() {
            for anc in entry.ancestors().skip(1).take(4) {
                if anc.join("pac.at").is_file() {
                    chosen = anc.to_path_buf();
                    break;
                }
            }
        }
        std::fs::canonicalize(&chosen)
            .map_err(|e| format!("aace.desktop/resolve-source {}: {e}", chosen.display()))?
    };

    let pkg = crate::aace_pipeline::package::resolve_app_package(&ui_root, &source)?;
    let pkg_sha = pkg["package_sha256"].as_str().unwrap_or("unknown");
    let pkg_tag = &pkg_sha[..pkg_sha.len().min(16)];
    let out_dir = cache_dir.join(format!("pkg-{pkg_tag}"));

    let build_args = AaceDesktopArgs {
        action: AaceDesktopAction::Run,
        source: source.clone(),
        backend,
        profile: AaceHostProfile::Standard,
        out: Some(out_dir.clone()),
        sdk: Some(sdk.sdk_root.clone()),
        frontend: Some(frontend.clone()),
        vm_src: vm_src.clone(),
        target: None,
        jobs: 4,
        json: false,
        self_check,
        reuse: true,
        verify: false,
        build_client: false,
        async_reads: Vec::new(),
        app_args: Vec::new(),
    };
    let summary = execute_build(
        &build_args,
        &ui_root,
        sdk,
        &frontend,
        vm_src.as_deref(),
        &source,
        &out_dir,
    )?;

    let mut run_cmd = Command::new(&summary.executable);
    if self_check {
        run_cmd.arg("--self-check");
    }
    let output = run_cmd.output().map_err(|e| {
        format!(
            "aace.desktop/run-native-exe {}: {e}",
            summary.executable
        )
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "aace.desktop/native-exe-failed: backend={} exit={:?}\nstdout:\n{}\nstderr:\n{}",
            backend.as_str(),
            output.status.code(),
            stdout.trim(),
            stderr.trim()
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok((summary, stdout))
}

/// Entry point invoked by `auto-ui-tool aace-desktop ...`. Returns process exit code.
pub fn run_cli(raw_args: &[String]) -> i32 {
    if raw_args.is_empty()
        || matches!(raw_args.first().map(String::as_str), Some("--help" | "-h" | "help"))
    {
        println!("{}", usage());
        return 0;
    }
    let args = match parse_args(raw_args) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            return 2;
        }
    };
    let ui_root = match find_ui_root() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    if args.action == AaceDesktopAction::InstallToolchain {
        let sdk = match resolve_sdk(args.sdk.as_deref(), &ui_root) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        };
        let frontend = match resolve_frontend(args.frontend.as_deref(), Some(&sdk.sdk_root), &ui_root)
        {
            Ok(f) => f,
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        };
        let vm_src = discover_vm_src(args.vm_src.as_deref(), Some(&sdk.sdk_root), Some(&ui_root));
        let dest = match args.out.clone().or_else(default_user_toolchain_dir) {
            Some(d) => d,
            None => {
                eprintln!("aace.toolchain/missing-out: pass --out <dir> or set HOME");
                return 1;
            }
        };
        return match execute_install_toolchain(&ui_root, &dest, &sdk, &frontend, vm_src.as_deref()) {
            Ok(summary) => {
                if args.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&summary).unwrap_or_else(|_| "{}".to_owned())
                    );
                } else {
                    println!(
                        "AACE toolchain installed OK: dir={} target={} sdk={} frontend={} vm_src_files={}",
                        summary.toolchain_dir,
                        summary.target_triple,
                        &summary.sdk_digest[..12.min(summary.sdk_digest.len())],
                        &summary.frontend_sha256[..12.min(summary.frontend_sha256.len())],
                        summary.vm_src_files
                    );
                }
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    let source = match resolve_source(&args.source) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let sdk = match resolve_sdk(args.sdk.as_deref(), &ui_root) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let frontend = match resolve_frontend(args.frontend.as_deref(), Some(&sdk.sdk_root), &ui_root) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let vm_src = match resolve_vm_src(
        args.backend,
        args.vm_src.as_deref(),
        Some(&sdk.sdk_root),
        &ui_root,
    ) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };

    match args.action {
        AaceDesktopAction::Check => {
            let summary = CheckSummary {
                ok: true,
                backend: args.backend.as_str().to_owned(),
                source: source.display().to_string(),
                sdk_root: sdk.sdk_root.display().to_string(),
                sdk_schema: sdk.manifest.schema.clone(),
                sdk_digest: sdk.manifest.sdk_digest.clone(),
                target_triple: sdk.manifest.target_triple.clone(),
                frontend: frontend.display().to_string(),
                vm_src: vm_src.map(|p| p.display().to_string()),
                zero_fallback_enforced: true,
            };
            if args.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&summary).unwrap_or_else(|_| "{}".to_owned())
                );
            } else {
                println!(
                    "AACE desktop check OK: backend={} target={} sdk={} ({})",
                    summary.backend,
                    summary.target_triple,
                    &summary.sdk_digest[..12.min(summary.sdk_digest.len())],
                    summary.source
                );
            }
            0
        }
        AaceDesktopAction::Build => {
            let out = args.out.as_ref().expect("validated in parse_args");
            match execute_build(
                &args,
                &ui_root,
                &sdk,
                &frontend,
                vm_src.as_deref(),
                &source,
                out,
            ) {
                Ok(summary) => {
                    if args.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&summary)
                                .unwrap_or_else(|_| "{}".to_owned())
                        );
                    } else {
                        println!(
                            "AACE desktop build OK: backend={} profile={} exe={} ({:.2} MiB, sha256={})",
                            summary.backend,
                            summary.profile,
                            summary.executable,
                            summary.bytes as f64 / 1_048_576.0,
                            &summary.sha256[..12.min(summary.sha256.len())]
                        );
                    }
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        AaceDesktopAction::Run => {
            let out = args.out.clone().unwrap_or_else(|| {
                let name = source
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("app");
                std::env::temp_dir()
                    .join("aace-desktop-run")
                    .join(format!("{name}-{}", args.backend.as_str()))
            });
            let summary = match execute_build(
                &args,
                &ui_root,
                &sdk,
                &frontend,
                vm_src.as_deref(),
                &source,
                &out,
            ) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("{e}");
                    return 1;
                }
            };
            let mut run_cmd = Command::new(&summary.executable);
            if args.self_check {
                run_cmd.arg("--self-check");
            }
            run_cmd.args(&args.app_args);
            match run_cmd.status() {
                Ok(st) => st.code().unwrap_or(1),
                Err(e) => {
                    eprintln!(
                        "aace.desktop/exec-failed: failed to launch {}: {e}",
                        summary.executable
                    );
                    1
                }
            }
        }
        AaceDesktopAction::ShellPack => {
            let out = args.out.as_ref().expect("validated in parse_args");
            match execute_shell_pack(
                &args,
                &ui_root,
                &sdk,
                &frontend,
                vm_src.as_deref(),
                &source,
                out,
            ) {
                Ok(summary) => {
                    if args.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&summary)
                                .unwrap_or_else(|_| "{}".to_owned())
                        );
                    } else {
                        println!(
                            "AACE shell-pack OK: backend={} faces={} verified={} crate={}",
                            summary.backend, summary.faces, summary.verified, summary.crate_dir
                        );
                    }
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        AaceDesktopAction::InstallToolchain => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parses_build_and_run_args_with_passthrough() {
        let parsed = parse_args(&vec_s(&[
            "run",
            "examples/ui/002-counter",
            "--backend",
            "aac",
            "--out",
            "/tmp/out-002",
            "--jobs",
            "4",
            "--reuse",
            "--self-check",
            "--",
            "--extra",
            "1",
        ]))
        .expect("parse run args");
        assert_eq!(parsed.action, AaceDesktopAction::Run);
        assert_eq!(parsed.backend, AaceDesktopBackend::Aac);
        assert_eq!(parsed.jobs, 4);
        assert!(parsed.reuse);
        assert!(parsed.self_check);
        assert_eq!(parsed.app_args, vec_s(&["--extra", "1"]));
    }

    #[test]
    fn rejects_vm_src_for_native_release_backends() {
        for b in ["aac", "aa2r"] {
            let err = parse_args(&vec_s(&[
                "build",
                "examples/ui/002-counter",
                "--backend",
                b,
                "--out",
                "/tmp/out",
                "--vm-src",
                "/tmp/vm",
            ]))
            .unwrap_err();
            assert!(
                err.contains("aace.desktop/zero-fallback"),
                "expected zero-fallback rejection for {b}, got: {err}"
            );
        }
    }

    #[test]
    fn rejects_invalid_backend_and_jobs() {
        assert!(parse_args(&vec_s(&["build", "app", "--backend", "race", "--out", "/tmp/o"]))
            .unwrap_err()
            .contains("invalid-backend"));
        assert!(parse_args(&vec_s(&[
            "build",
            "app",
            "--backend",
            "aac",
            "--out",
            "/tmp/o",
            "--jobs",
            "99"
        ]))
        .unwrap_err()
        .contains("invalid-jobs"));
    }

    #[test]
    fn verifies_build_record_and_detects_tampering() {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("auto-counter");
        std::fs::write(&exe, b"native-elf-bytes").expect("write exe");
        let (sha, bytes) = sha256_file_hex(&exe).expect("hash exe");
        let record = BuildRecord {
            backend: "aac".to_owned(),
            profile: "standard".to_owned(),
            package: "deadbeef".to_owned(),
            frontend_seconds: 0.1,
            compile_seconds: 1.0,
            link_seconds: 2.0,
            executable: exe.display().to_string(),
            bytes,
            sha256: sha,
        };
        std::fs::write(
            dir.path().join("build.json"),
            serde_json::to_string_pretty(&record).unwrap(),
        )
        .expect("write build.json");

        // Matching backend passes.
        let verified = verify_build_record(dir.path(), AaceDesktopBackend::Aac).expect("verify");
        assert_eq!(verified.backend, "aac");

        // Backend mismatch rejected.
        let mismatch = verify_build_record(dir.path(), AaceDesktopBackend::Aa2r).unwrap_err();
        assert!(mismatch.contains("backend-mismatch"), "{mismatch}");

        // Tampered binary rejected.
        std::fs::write(&exe, b"tampered-bytes").expect("tamper exe");
        let tampered = verify_build_record(dir.path(), AaceDesktopBackend::Aac).unwrap_err();
        assert!(tampered.contains("provenance-tampered"), "{tampered}");
    }

    #[test]
    fn parses_async_reads_and_shell_pack_args() {
        let build = parse_args(&vec_s(&[
            "build",
            "/tmp/auto-calendar",
            "--backend",
            "aac",
            "--out",
            "/tmp/cal-out",
            "--async-read",
            "RunSearch=events_search",
            "--async-read",
            "ExportIcs=export_ics",
        ]))
        .expect("parse async-read build args");
        assert_eq!(
            build.async_reads,
            vec![
                ("RunSearch".to_owned(), "events_search".to_owned()),
                ("ExportIcs".to_owned(), "export_ics".to_owned()),
            ]
        );
        let bad = parse_args(&vec_s(&[
            "build",
            "/tmp/cal",
            "--backend",
            "aac",
            "--out",
            "/tmp/o",
            "--async-read",
            "MissingEquals",
        ]))
        .unwrap_err();
        assert!(bad.contains("invalid-async-read"), "{bad}");

        let sp = parse_args(&vec_s(&[
            "shell-pack",
            "/tmp/auto-os/shell",
            "--backend",
            "aa2r",
            "--out",
            "/tmp/sp-out",
            "--verify",
            "--json",
        ]))
        .expect("parse shell-pack args");
        assert_eq!(sp.action, AaceDesktopAction::ShellPack);
        assert_eq!(sp.backend, AaceDesktopBackend::Aa2r);
        assert!(sp.verify);
        assert!(sp.json);

        let zf = parse_args(&vec_s(&[
            "shell-pack",
            "/tmp/auto-os/shell",
            "--backend",
            "aac",
            "--out",
            "/tmp/sp-out",
            "--vm-src",
            "/tmp/vm",
        ]))
        .unwrap_err();
        assert!(zf.contains("aace.desktop/zero-fallback"), "{zf}");
    }

    #[test]
    fn parses_host_profile_and_rejects_invalid() {
        let def = parse_args(&vec_s(&[
            "build",
            "examples/ui/002-counter",
            "--backend",
            "aac",
            "--out",
            "/tmp/o",
        ]))
        .expect("default profile");
        assert_eq!(def.profile, AaceHostProfile::Standard);

        let cmp = parse_args(&vec_s(&[
            "build",
            "examples/ui/002-counter",
            "--backend",
            "aac",
            "--profile",
            "compact",
            "--out",
            "/tmp/o",
        ]))
        .expect("compact profile");
        assert_eq!(cmp.profile, AaceHostProfile::Compact);

        let bad = parse_args(&vec_s(&[
            "build",
            "examples/ui/002-counter",
            "--backend",
            "aac",
            "--profile",
            "tiny",
            "--out",
            "/tmp/o",
        ]))
        .unwrap_err();
        assert!(bad.contains("invalid-profile"), "{bad}");

        let sp_client = parse_args(&vec_s(&[
            "shell-pack",
            "/tmp/auto-os/shell",
            "--backend",
            "aac",
            "--profile",
            "compact",
            "--build-client",
            "--out",
            "/tmp/sp-client",
        ]))
        .expect("shell-pack --build-client --profile compact");
        assert!(sp_client.build_client);
        assert_eq!(sp_client.profile, AaceHostProfile::Compact);
    }

    #[test]
    fn verifies_shell_pack_record_and_detects_tampering() {
        let dir = tempfile::tempdir().expect("tempdir");
        let crate_dir = dir.path().join("crate");
        let lib_dir = dir.path().join("lib");
        std::fs::create_dir_all(crate_dir.join("src")).unwrap();
        std::fs::create_dir_all(&lib_dir).unwrap();
        let manifest = crate_dir.join("Cargo.toml");
        std::fs::write(&manifest, "[package]\nname = \"sp\"\n").unwrap();

        let mut faces = Vec::new();
        for id in ["shell", "desktop", "switcher", "notification_center", "dashboard"] {
            let src = dir.path().join(format!("{id}.at"));
            let rs = crate_dir.join("src").join(format!("{id}.rs"));
            let lib = lib_dir.join(format!("libface_{id}.a"));
            std::fs::write(&src, format!("widget {id} {{}}")).unwrap();
            std::fs::write(&rs, format!("pub struct {id};")).unwrap();
            std::fs::write(&lib, format!("archive-{id}")).unwrap();
            let (s_sha, _) = sha256_file_hex(&src).unwrap();
            let (r_sha, _) = sha256_file_hex(&rs).unwrap();
            let (l_sha, _) = sha256_file_hex(&lib).unwrap();
            faces.push(ShellPackFaceRecord {
                id: id.to_owned(),
                widget: id.to_owned(),
                source: src.display().to_string(),
                source_sha256: s_sha,
                rust: rs.display().to_string(),
                rust_sha256: r_sha,
                library_sha256: Some(l_sha),
                fields: 1,
                messages: 1,
                functions: 1,
            });
        }
        let rec = ShellPackRecord {
            schema: "aace.shell-pack/1".to_owned(),
            backend: "aac".to_owned(),
            profile: "standard".to_owned(),
            shell_dir: dir.path().display().to_string(),
            crate_dir: crate_dir.display().to_string(),
            crate_name: "aace-shell-pack-aac".to_owned(),
            manifest_path: manifest.display().to_string(),
            client_bin_name: "aace-shell-client".to_owned(),
            sdk_digest: "abc".to_owned(),
            frontend_digest: "def".to_owned(),
            compile_seconds: 1.0,
            faces,
        };
        std::fs::write(
            dir.path().join("shell-pack-build.json"),
            serde_json::to_string_pretty(&rec).unwrap(),
        )
        .unwrap();

        let ok = verify_shell_pack_record(dir.path(), AaceDesktopBackend::Aac).expect("valid");
        assert_eq!(ok.faces.len(), 5);

        let mismatch = verify_shell_pack_record(dir.path(), AaceDesktopBackend::Aa2r).unwrap_err();
        assert!(mismatch.contains("backend-mismatch"), "{mismatch}");

        std::fs::write(lib_dir.join("libface_shell.a"), b"corrupted").unwrap();
        let tampered = verify_shell_pack_record(dir.path(), AaceDesktopBackend::Aac).unwrap_err();
        assert!(tampered.contains("provenance-tampered"), "{tampered}");
    }

    #[test]
    fn parses_install_toolchain_subcommand() {
        let a = parse_args(&vec_s(&[
            "install-toolchain",
            "--out",
            "/tmp/aace-home",
            "--json",
        ]))
        .expect("parse install-toolchain");
        assert_eq!(a.action, AaceDesktopAction::InstallToolchain);
        assert_eq!(a.out.as_deref(), Some(Path::new("/tmp/aace-home")));
        assert!(a.json);

        let def = parse_args(&vec_s(&["install-toolchain"])).expect("default out");
        assert_eq!(def.action, AaceDesktopAction::InstallToolchain);
        assert!(def.out.is_none());
    }

    #[test]
    fn discovers_toolchain_from_auto_aace_home_and_respects_no_auto_discover() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("aace-home");
        std::fs::create_dir_all(home.join("sdk")).unwrap();
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::create_dir_all(home.join("vm-src")).unwrap();
        std::fs::write(home.join("sdk/sdk-manifest.json"), "{}").unwrap();
        let fe_name = if cfg!(windows) {
            "ui-frontend.exe"
        } else {
            "ui-frontend"
        };
        std::fs::write(home.join("bin").join(fe_name), "stub").unwrap();
        std::fs::write(home.join("vm-src/vm.rs"), "// stub").unwrap();

        let keys = [
            "AUTO_AACE_SDK",
            "AUTO_AACE_SDK_ROOT",
            "AUTO_AACE_FRONTEND",
            "AUTO_AACE_VM_SRC",
            AACE_HOME_ENV,
            AACE_NO_AUTO_DISCOVER_ENV,
        ];
        let saved: Vec<(&str, Option<std::ffi::OsString>)> =
            keys.iter().map(|&k| (k, std::env::var_os(k))).collect();
        for &k in &keys {
            std::env::remove_var(k);
        }
        std::env::set_var(AACE_HOME_ENV, &home);

        let found_sdk = discover_sdk_root(None, None);
        let found_fe = discover_frontend(None, found_sdk.as_deref(), None);
        let found_vm = discover_vm_src(None, found_sdk.as_deref(), None);
        assert_eq!(found_sdk.as_deref(), Some(home.join("sdk").as_path()));
        assert_eq!(found_fe.as_deref(), Some(home.join("bin").join(fe_name).as_path()));
        assert_eq!(found_vm.as_deref(), Some(home.join("vm-src").as_path()));

        std::env::set_var(AACE_NO_AUTO_DISCOVER_ENV, "1");
        assert_eq!(discover_sdk_root(None, None), None);
        assert_eq!(discover_frontend(None, None, None), None);
        assert_eq!(discover_vm_src(None, None, None), None);

        for (k, v) in saved {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }
}
