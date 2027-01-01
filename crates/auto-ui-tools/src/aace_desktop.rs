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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AaceDesktopAction {
    Check,
    Build,
    Run,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AaceDesktopArgs {
    pub action: AaceDesktopAction,
    pub source: PathBuf,
    pub backend: AaceDesktopBackend,
    pub out: Option<PathBuf>,
    pub sdk: Option<PathBuf>,
    pub frontend: Option<PathBuf>,
    pub vm_src: Option<PathBuf>,
    pub target: Option<PathBuf>,
    pub jobs: usize,
    pub json: bool,
    pub self_check: bool,
    pub reuse: bool,
    pub app_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BuildRecord {
    pub backend: String,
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

pub fn usage() -> &'static str {
    "Usage:\n\
       auto-ui-tool aace-desktop check <source> --backend <aav|aac|aa2r> [options]\n\
       auto-ui-tool aace-desktop build <source> --backend <aav|aac|aa2r> --out <dir> [options]\n\
       auto-ui-tool aace-desktop run   <source> --backend <aav|aac|aa2r> [--out <dir>] [--reuse] [--self-check] [options] [-- <app-args>...]\n\
     Options:\n\
       --backend <aav|aac|aa2r>   AACE execution backend (default for check: aac)\n\
       --out <dir>                Output directory for build artifacts\n\
       --sdk <dir>                Offline m8.aace-sdk/1 directory (or AUTO_AACE_SDK)\n\
       --frontend <bin>           AGE ui-frontend executable (or AUTO_AACE_FRONTEND)\n\
       --vm-src <dir>             AAV VM source dir (required for aav, rejected for aac/aa2r; or AUTO_AACE_VM_SRC)\n\
       --target <dir>             Shared Cargo target directory (or AUTO_AACE_TARGET)\n\
       --jobs <1..8>              Parallel AACE compile workers (default: 4)\n\
       --reuse                    Reuse an existing verified build in --out when present\n\
       --self-check               Pass --self-check to the built desktop executable\n\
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
        other => {
            return Err(format!(
                "aace.desktop/unknown-subcommand: '{other}' (expected check, build, or run)\n{}",
                usage()
            ));
        }
    };

    let mut source: Option<PathBuf> = None;
    let mut backend: Option<AaceDesktopBackend> = None;
    let mut out: Option<PathBuf> = None;
    let mut sdk: Option<PathBuf> = None;
    let mut frontend: Option<PathBuf> = None;
    let mut vm_src: Option<PathBuf> = None;
    let mut target: Option<PathBuf> = None;
    let mut jobs: usize = 4;
    let mut json = false;
    let mut self_check = false;
    let mut reuse = false;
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
            "--source" => source = Some(PathBuf::from(next_val("--source", &mut i)?)),
            "--backend" => backend = Some(AaceDesktopBackend::parse(&next_val("--backend", &mut i)?)?),
            "--out" => out = Some(PathBuf::from(next_val("--out", &mut i)?)),
            "--sdk" => sdk = Some(PathBuf::from(next_val("--sdk", &mut i)?)),
            "--frontend" => frontend = Some(PathBuf::from(next_val("--frontend", &mut i)?)),
            "--vm-src" => vm_src = Some(PathBuf::from(next_val("--vm-src", &mut i)?)),
            "--target" => target = Some(PathBuf::from(next_val("--target", &mut i)?)),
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

    let source = source.ok_or_else(|| {
        "aace.desktop/missing-source: provide <source> directory or .at file".to_owned()
    })?;
    let backend = match (action, backend) {
        (_, Some(b)) => b,
        (AaceDesktopAction::Check, None) => AaceDesktopBackend::Aac,
        (_, None) => {
            return Err(
                "aace.desktop/missing-backend: --backend <aav|aac|aa2r> is required".to_owned(),
            );
        }
    };
    if action == AaceDesktopAction::Build && out.is_none() {
        return Err("aace.desktop/missing-out: --out <dir> is required for build".to_owned());
    }
    // Enforce zero-fallback contract right at argument parsing when --vm-src is explicit.
    if !backend.requires_vm_src() && vm_src.is_some() {
        return Err(format!(
            "aace.desktop/zero-fallback: --vm-src is forbidden with --backend {} (native Release paths cannot link AAV)",
            backend.as_str()
        ));
    }

    Ok(AaceDesktopArgs {
        action,
        source,
        backend,
        out,
        sdk,
        frontend,
        vm_src,
        target,
        jobs,
        json,
        self_check,
        reuse,
        app_args,
    })
}

fn find_ui_root() -> Result<PathBuf, String> {
    // 1. Explicit override for relocatable deployments.
    if let Ok(raw) = std::env::var("AUTO_UI_ROOT") {
        let p = PathBuf::from(raw);
        if p.join("scripts/aace_app.py").is_file() {
            return Ok(p);
        }
    }
    // 2. Compile-time crate root (works directly in workspace and worktrees).
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(ui_root) = manifest_dir.parent().and_then(|p| p.parent()) {
        if ui_root.join("scripts/aace_app.py").is_file() {
            return Ok(ui_root.to_path_buf());
        }
    }
    // 3. Walk ancestors of current executable.
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            if anc.join("scripts/aace_app.py").is_file() {
                return Ok(anc.to_path_buf());
            }
        }
    }
    Err("aace.desktop/missing-scripts: unable to locate auto-ui/scripts/aace_app.py (set AUTO_UI_ROOT)".to_owned())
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

fn resolve_sdk(explicit: Option<&Path>, ui_root: &Path) -> Result<ValidatedAaceSdk, String> {
    let sdk_path = explicit
        .map(PathBuf::from)
        .or_else(|| env_path("AUTO_AACE_SDK"))
        .or_else(|| {
            let pa = discover_plan_artifacts(ui_root)?;
            let cand = pa.join("plan-1526/sdk-v1");
            cand.join("sdk-manifest.json").is_file().then_some(cand)
        })
        .ok_or_else(|| {
            "aace.desktop/missing-sdk: pass --sdk <dir> or set AUTO_AACE_SDK".to_owned()
        })?;
    validate_sdk_manifest(&sdk_path)
        .map_err(|err| format!("aace.desktop/sdk-invalid: {err}"))
}

fn resolve_frontend(explicit: Option<&Path>, ui_root: &Path) -> Result<PathBuf, String> {
    let path = explicit
        .map(PathBuf::from)
        .or_else(|| env_path("AUTO_AACE_FRONTEND"))
        .or_else(|| {
            let pa = discover_plan_artifacts(ui_root)?;
            for rel in [
                "aace-spark/ui-frontend/bin/ui-frontend",
                "aace-spark/ui-frontend/bin/ui-frontend.exe",
            ] {
                let cand = pa.join(rel);
                if cand.is_file() {
                    return Some(cand);
                }
            }
            None
        })
        .ok_or_else(|| {
            "aace.desktop/missing-frontend: pass --frontend <bin> or set AUTO_AACE_FRONTEND"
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
    let path = explicit
        .map(PathBuf::from)
        .or_else(|| env_path("AUTO_AACE_VM_SRC"))
        .or_else(|| {
            let pa = discover_plan_artifacts(ui_root)?;
            let cand = pa.join("aace-spark/aav-ui/workspace/aav_ui_recovered/src");
            cand.is_dir().then_some(cand)
        })
        .ok_or_else(|| {
            "aace.desktop/missing-vm-src: --backend aav requires --vm-src <dir> or AUTO_AACE_VM_SRC"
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
            return Ok(BuildSummary {
                ok: true,
                reused: true,
                backend: rec.backend,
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
    let script = ui_root.join("scripts/aace_app.py");
    let python = std::env::var("AUTO_AACE_PYTHON").unwrap_or_else(|_| "python3".to_owned());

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
        .arg(args.jobs.to_string());
    if let Some(vm) = vm_src {
        cmd.arg("--vm-src").arg(vm);
    }
    // Preserve Linux X11 desktop build defaults when running under X11 or requested.
    if cfg!(target_os = "linux")
        && std::env::var_os("AUTO_UI_LINUX_X11").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
    {
        cmd.env("AUTO_UI_LINUX_X11", "1");
    }

    let output = cmd.output().map_err(|e| {
        format!(
            "aace.desktop/spawn-builder: failed to invoke {python} {}: {e}",
            script.display()
        )
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "aace.desktop/build-failed: backend={} exit={:?}\nstdout:\n{}\nstderr:\n{}",
            args.backend.as_str(),
            output.status.code(),
            stdout.trim(),
            stderr.trim()
        ));
    }

    let rec = verify_build_record(out, args.backend)?;
    Ok(BuildSummary {
        ok: true,
        reused: false,
        backend: rec.backend,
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
    let frontend = match resolve_frontend(args.frontend.as_deref(), &ui_root) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let vm_src = match resolve_vm_src(args.backend, args.vm_src.as_deref(), &ui_root) {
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
                            "AACE desktop build OK: backend={} exe={} ({:.2} MiB, sha256={})",
                            summary.backend,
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
}
