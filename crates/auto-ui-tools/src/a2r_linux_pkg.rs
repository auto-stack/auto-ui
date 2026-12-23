//! PLAN-251 (M3 W2 B03): Checked ACE A2R precompiled Linux app package emitter,
//! manifest/release-identity verifier, and atomic promotion helper.
//!
//! Producer/consumer contract (`auto.app/1` + `auto.release/1`):
//! - Every static app binary (`bin/autonix-<app_id>`) links the verbatim
//!   `ace-a2x-rust` output in sibling crate `a2r_biz` (`#[export_name = ...]`).
//! - Event handlers (`on` + view lambdas) and text leaves call strictly into
//!   those statically linked ACE A2R functions; `view()` only projects state
//!   and texts read back from `a2r_biz`.
//! - Never falls back to `RustGenerator` business logic or runtime compilation.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const PACKAGE_MANIFEST_SCHEMA: &str = "auto.app/1";
pub const PACKAGE_ENGINE_A2R: &str = "a2r";
pub const LINUX_X86_64_ARCH: &str = "x86_64";
pub const LINUX_X86_64_ABI: &str = "x86_64-unknown-linux-gnu.2.42";
pub const LINUX_AARCH64_ARCH: &str = "aarch64";
pub const LINUX_AARCH64_DEV_ABI: &str = "aarch64-unknown-linux-gnu";
pub const RELEASE_IDENTITY_SCHEMA: &str = "auto.release/1";
pub const RELEASE_SIGNATURE_STATUS: &str = auto_ui_runtime::linux_package::AUNIX_RELEASE_STATUS;
pub const SPARK_DEV_RELEASE_SIGNATURE_STATUS: &str = "spark-arm64-dev-unsigned";
pub const ALLOWED_RENDER_MODES: [&str; 2] = ["independent", "rq"];

/// Explicit, mutually exclusive package target profile (PLAN-271).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageTarget {
    /// Default Aunix COSMIC/Wayland x86-64 release package (`OS-099`).
    AunixX86_64,
    /// Opt-in DGX Spark ARM64 X11 development package (`PLAN-271`).
    SparkArm64Dev,
}

impl PackageTarget {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "aunix-x86_64" => Ok(Self::AunixX86_64),
            "spark-arm64-dev" => Ok(Self::SparkArm64Dev),
            other => Err(format!(
                "package.target: unsupported target `{other}` (expected `aunix-x86_64` or `spark-arm64-dev`)"
            )),
        }
    }

    pub fn as_cli_str(self) -> &'static str {
        match self {
            Self::AunixX86_64 => "aunix-x86_64",
            Self::SparkArm64Dev => "spark-arm64-dev",
        }
    }

    pub fn arch(self) -> &'static str {
        match self {
            Self::AunixX86_64 => LINUX_X86_64_ARCH,
            Self::SparkArm64Dev => LINUX_AARCH64_ARCH,
        }
    }

    pub fn abi(self) -> &'static str {
        match self {
            Self::AunixX86_64 => LINUX_X86_64_ABI,
            Self::SparkArm64Dev => LINUX_AARCH64_DEV_ABI,
        }
    }

    pub fn runtime_features(self) -> &'static [&'static str] {
        match self {
            Self::AunixX86_64 => &[],
            Self::SparkArm64Dev => &["linux-x11"],
        }
    }

    pub fn release_signature_status(self) -> &'static str {
        match self {
            Self::AunixX86_64 => RELEASE_SIGNATURE_STATUS,
            Self::SparkArm64Dev => SPARK_DEV_RELEASE_SIGNATURE_STATUS,
        }
    }

    pub(crate) fn image_format(self) -> crate::rust_ui::PublishableImageFormat {
        match self {
            Self::AunixX86_64 => crate::rust_ui::PublishableImageFormat::ElfX86_64,
            Self::SparkArm64Dev => crate::rust_ui::PublishableImageFormat::ElfAarch64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinuxAppEmitter {
    /// Try `checked-a2r` first; fall back cleanly to `rust-ui` on multi-unit
    /// `store` / `source.age.component-unsupported` apps such as `015-notes`.
    #[default]
    Auto,
    CheckedA2r,
    RustUi,
}

impl LinuxAppEmitter {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "auto" => Ok(Self::Auto),
            "checked-a2r" => Ok(Self::CheckedA2r),
            "rust-ui" => Ok(Self::RustUi),
            other => Err(format!(
                "unknown emitter `{other}` (expected `auto`, `checked-a2r`, or `rust-ui`)"
            )),
        }
    }

    pub fn as_cli_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::CheckedA2r => "checked-a2r",
            Self::RustUi => "rust-ui",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceManifestEntry {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanonicalSourceManifest {
    pub text: String,
    pub source_sha256: String,
    pub entries: Vec<SourceManifestEntry>,
}

pub use auto_ui_runtime::linux_package::{
    validate_safe_native_lib_rel_path, NativeLibEntry,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageManifest {
    pub schema: String,
    pub app_id: String,
    pub engine: String,
    pub entry: String,
    pub arch: String,
    pub abi: String,
    pub render_modes: Vec<String>,
    pub services: Vec<String>,
    pub source_sha256: String,
    pub elf_sha256: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_libs: Vec<NativeLibEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseIdentity {
    pub schema: String,
    pub app_id: String,
    pub manifest_sha256: String,
    pub source_sha256: String,
    pub elf_sha256: String,
    pub entry: String,
    pub arch: String,
    pub abi: String,
    pub render_modes: Vec<String>,
    pub services: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_libs: Vec<NativeLibEntry>,
    pub signature_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HandlerTraceEntry {
    pub ordinal: u32,
    pub msg: String,
    pub symbol: String,
    pub def_id: String,
    pub params: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellTraceEntry {
    pub name: String,
    pub ty: String,
    pub width: u32,
    pub symbol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BuildRecord {
    pub schema: String,
    pub app_id: String,
    pub engine: String,
    pub arch: String,
    pub abi: String,
    pub services: Vec<String>,
    pub source_sha256: String,
    pub source_manifest: Vec<SourceManifestEntry>,
    pub a2r_lib_rs_sha256: String,
    pub producer_tool: String,
    pub handlers: Vec<HandlerTraceEntry>,
    pub cells: Vec<CellTraceEntry>,
    pub text_count: usize,
    pub shortcuts: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_libs: Vec<NativeLibEntry>,
}

/// Inspect and hash a `--native-lib <rel>=<src>` argument for `target`.
pub fn parse_and_hash_native_lib(
    spec: &str,
    target: PackageTarget,
) -> Result<(NativeLibEntry, PathBuf), String> {
    let (rel_raw, src_raw) = spec.split_once('=').ok_or_else(|| {
        format!("package.native_lib: invalid `--native-lib` spec `{spec}` (expected `<rel_path>=<src_path>`)")
    })?;
    let rel_path = validate_safe_native_lib_rel_path(rel_raw)?;
    let _ = rel_path;
    let src_path = PathBuf::from(src_raw);
    let meta = fs::symlink_metadata(&src_path).map_err(|e| {
        format!(
            "package.native_lib: missing or unreadable `{}` ({e})",
            src_path.display()
        )
    })?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!(
            "package.native_lib: `{}` must be a regular non-symlink file",
            src_path.display()
        ));
    }
    crate::rust_ui::verify_shared_library_for(&src_path, target.image_format()).map_err(|e| {
        format!(
            "package.native_lib: ELF check failed for {}: {e}",
            src_path.display()
        )
    })?;
    let sha256 = sha256_file(&src_path)?;
    Ok((
        NativeLibEntry {
            path: rel_raw.to_string(),
            arch: target.arch().to_string(),
            abi: target.abi().to_string(),
            sha256,
        },
        src_path,
    ))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

fn is_lower_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn validate_app_id(app_id: &str) -> Result<(), String> {
    if app_id.is_empty()
        || !app_id
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
    {
        return Err(format!(
            "package.manifest: invalid app_id `{app_id}` (must match [a-z0-9_-]+)"
        ));
    }
    Ok(())
}

pub fn bin_name_for_app(app_id: &str) -> String {
    format!("autonix-{app_id}")
}

fn collect_at_files_rel(
    root: &Path,
    dir: &Path,
    prefix: &str,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let mut children: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("read {}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .collect();
    children.sort();
    for path in children {
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("stat {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "source.manifest: symlink `{}` is forbidden in checked inputs",
                path.display()
            ));
        }
        if meta.is_dir() {
            collect_at_files_rel(root, &path, prefix, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("at")
            || path.file_name().and_then(|s| s.to_str()) == Some("theme-package.json")
        {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| format!("strip prefix {}: {e}", path.display()))?;
            let norm = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let logical = if prefix.is_empty() {
                norm
            } else {
                format!("{prefix}/{norm}")
            };
            out.insert(logical, sha256_file(&path)?);
        }
    }
    Ok(())
}

/// Build the deterministic canonical source manifest `<logical_path> <sha256>\n`
/// and compute `source_sha256` over its raw UTF-8 LF bytes.
pub fn collect_canonical_source_manifest(
    project_dir: &Path,
) -> Result<CanonicalSourceManifest, String> {
    let mut by_path: BTreeMap<String, String> = BTreeMap::new();
    let pac_path = project_dir.join("pac.at");
    if pac_path.is_file() {
        by_path.insert("pac.at".to_string(), sha256_file(&pac_path)?);
        let doc = auto_project_model::parse_file(&pac_path)
            .map_err(|e| format!("source.manifest: parse {}: {e}", pac_path.display()))?;
        for dep in &doc.deps {
            if let Some(rel) = &dep.path {
                let dep_dir = project_dir.join(rel);
                if dep_dir.is_dir() {
                    let prefix = format!("deps/{}", dep.name);
                    collect_at_files_rel(&dep_dir, &dep_dir, &prefix, &mut by_path)?;
                }
            }
        }
    }

    // Bind native source too. Only regular files beneath the project can
    // participate in this manifest, including each ancestor component.
    for (_, relative) in auto_api_gen::sidecar::load_sidecar(project_dir).modules {
        let mut file = project_dir.to_owned();
        for part in relative.components() {
            let std::path::Component::Normal(name) = part else {
                return Err(format!("source.manifest: invalid sidecar path {relative:?}"));
            };
            file.push(name);
            let meta = fs::symlink_metadata(&file)
                .map_err(|e| format!("source.manifest: sidecar {relative:?}: {e}"))?;
            if meta.is_symlink() {
                return Err(format!("source.manifest: symlink in sidecar {relative:?}"));
            }
        }
        if !file.is_file() {
            return Err(format!("source.manifest: missing sidecar {relative:?}"));
        }
        by_path.insert(relative.to_string_lossy().replace('\\', "/"), sha256_file(&file)?);
    }

    let front_dir = project_dir.join("src").join("front");
    if !front_dir.is_dir() {
        return Err(format!(
            "source.manifest: missing frontend directory {}",
            front_dir.display()
        ));
    }
    collect_at_files_rel(project_dir, &front_dir, "", &mut by_path)?;
    let back_dir = project_dir.join("src").join("back");
    if back_dir.is_dir() {
        collect_at_files_rel(project_dir, &back_dir, "", &mut by_path)?;
    }
    if !by_path.keys().any(|k| k.ends_with(".at")) {
        return Err(format!(
            "source.manifest: no .at sources under {}",
            front_dir.display()
        ));
    }

    let mut text = String::new();
    let mut entries = Vec::with_capacity(by_path.len());
    for (path, sha256) in by_path {
        text.push_str(&format!("{path} {sha256}\n"));
        entries.push(SourceManifestEntry { path, sha256 });
    }
    let source_sha256 = sha256_hex(text.as_bytes());
    Ok(CanonicalSourceManifest {
        text,
        source_sha256,
        entries,
    })
}

fn validate_safe_rel_entry(entry: &str, app_id: &str) -> Result<PathBuf, String> {
    if entry.is_empty() || entry.starts_with('/') || entry.contains('\\') {
        return Err(format!(
            "package.manifest: invalid relative entry `{entry}`"
        ));
    }
    let p = Path::new(entry);
    let mut comps = Vec::new();
    for c in p.components() {
        match c {
            Component::Normal(s) => comps.push(s.to_string_lossy().into_owned()),
            _ => {
                return Err(format!(
                    "package.manifest: entry `{entry}` must not contain traversal or root segments"
                ))
            }
        }
    }
    let expected = format!("bin/{}", bin_name_for_app(app_id));
    if entry != expected || comps.len() != 2 {
        return Err(format!(
            "package.manifest: entry `{entry}` must equal `{expected}`"
        ));
    }
    Ok(p.to_path_buf())
}

fn verify_desktop_entry(pkg_root: &Path, manifest: &PackageManifest) -> Result<(), String> {
    let apps_dir = pkg_root.join("share").join("applications");
    if !apps_dir.is_dir() {
        return Err(format!(
            "package.manifest: missing desktop directory {}",
            apps_dir.display()
        ));
    }
    let expected_name = format!("{}.desktop", bin_name_for_app(&manifest.app_id));
    let expected_file = apps_dir.join(&expected_name);
    if !expected_file.is_file() {
        return Err(format!(
            "package.manifest: missing desktop entry {}",
            expected_file.display()
        ));
    }
    for item in fs::read_dir(&apps_dir)
        .map_err(|e| format!("read {}: {e}", apps_dir.display()))?
        .flatten()
    {
        if item.file_name().to_string_lossy() != expected_name {
            return Err(format!(
                "package.manifest: unexpected desktop file `{}` for app_id `{}`",
                item.path().display(),
                manifest.app_id
            ));
        }
    }
    let content = fs::read_to_string(&expected_file)
        .map_err(|e| format!("read {}: {e}", expected_file.display()))?;
    auto_ui_runtime::linux_package::verify_desktop_entry(
        &content,
        &manifest.app_id,
        &bin_name_for_app(&manifest.app_id),
    )
    .map_err(|e| format!("package.manifest: {e}"))
}

/// Verify an extracted or installed read-only A2R package directory.
/// Optionally compares against an independent [`ReleaseIdentity`] so a mutated
/// package + self-consistent manifest cannot impersonate an approved release.
pub fn verify_package_dir(
    pkg_root: &Path,
    expected: Option<&ReleaseIdentity>,
) -> Result<PackageManifest, String> {
    verify_package_dir_for_target(pkg_root, expected, PackageTarget::AunixX86_64)
}

pub fn verify_package_dir_for_target(
    pkg_root: &Path,
    expected: Option<&ReleaseIdentity>,
    target: PackageTarget,
) -> Result<PackageManifest, String> {
    let manifest_path = pkg_root.join("package-manifest.json");
    let manifest_bytes = fs::read(&manifest_path).map_err(|e| {
        format!(
            "package.manifest: missing or unreadable {}: {e}",
            manifest_path.display()
        )
    })?;
    let manifest: PackageManifest = serde_json::from_slice(&manifest_bytes).map_err(|e| {
        format!(
            "package.manifest: invalid JSON in {}: {e}",
            manifest_path.display()
        )
    })?;

    if manifest.schema != PACKAGE_MANIFEST_SCHEMA {
        return Err(format!(
            "package.manifest: unsupported schema `{}` (expected `{PACKAGE_MANIFEST_SCHEMA}`)",
            manifest.schema
        ));
    }
    validate_app_id(&manifest.app_id)?;
    if manifest.engine != PACKAGE_ENGINE_A2R {
        return Err(format!(
            "package.manifest: unsupported engine `{}` (expected `{PACKAGE_ENGINE_A2R}`)",
            manifest.engine
        ));
    }
    let rel_entry = validate_safe_rel_entry(&manifest.entry, &manifest.app_id)?;
    let expected_arch = target.arch();
    let expected_abi = target.abi();
    if manifest.arch != expected_arch {
        return Err(format!(
            "package.manifest: unsupported arch `{}` (expected `{expected_arch}` for `{}`)",
            manifest.arch,
            target.as_cli_str()
        ));
    }
    if manifest.abi != expected_abi {
        return Err(format!(
            "package.manifest: unsupported abi `{}` (expected `{expected_abi}` for `{}`)",
            manifest.abi,
            target.as_cli_str()
        ));
    }
    if manifest.render_modes.is_empty() {
        return Err("package.manifest: render_modes must not be empty".to_string());
    }
    let mut seen_modes = BTreeSet::new();
    for mode in &manifest.render_modes {
        if !ALLOWED_RENDER_MODES.contains(&mode.as_str()) {
            return Err(format!(
                "package.manifest: unknown render_mode `{mode}`"
            ));
        }
        if !seen_modes.insert(mode.as_str()) {
            return Err(format!(
                "package.manifest: duplicate render_mode `{mode}`"
            ));
        }
    }
    let mut seen_services = BTreeSet::new();
    for svc in &manifest.services {
        if svc.is_empty()
            || !svc
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
        {
            return Err(format!("package.manifest: invalid service id `{svc}`"));
        }
        if !seen_services.insert(svc.as_str()) {
            return Err(format!("package.manifest: duplicate service id `{svc}`"));
        }
    }
    if !is_lower_hex64(&manifest.source_sha256) {
        return Err(format!(
            "package.manifest: invalid source_sha256 `{}`",
            manifest.source_sha256
        ));
    }
    if !is_lower_hex64(&manifest.elf_sha256) {
        return Err(format!(
            "package.manifest: invalid elf_sha256 `{}`",
            manifest.elf_sha256
        ));
    }

    let entry_path = pkg_root.join(&rel_entry);
    let entry_meta = fs::symlink_metadata(&entry_path).map_err(|e| {
        format!(
            "package.manifest: missing entry `{}` ({e})",
            entry_path.display()
        )
    })?;
    if entry_meta.file_type().is_symlink() || !entry_meta.is_file() {
        return Err(format!(
            "package.manifest: entry `{}` must be a regular non-symlink file",
            entry_path.display()
        ));
    }
    let canon_root = fs::canonicalize(pkg_root)
        .map_err(|e| format!("canonicalize {}: {e}", pkg_root.display()))?;
    let canon_entry = fs::canonicalize(&entry_path)
        .map_err(|e| format!("canonicalize {}: {e}", entry_path.display()))?;
    if !canon_entry.starts_with(&canon_root) {
        return Err(format!(
            "package.manifest: entry `{}` escapes package root",
            entry_path.display()
        ));
    }

    crate::rust_ui::verify_publishable_image_for(&entry_path, target.image_format())
        .map_err(|e| format!("package.manifest: ELF check failed for {}: {e}", manifest.entry))?;

    let actual_elf_sha = sha256_file(&entry_path)?;
    if actual_elf_sha != manifest.elf_sha256 {
        return Err(format!(
            "package.manifest: elf_sha256 mismatch (declared {}, actual {actual_elf_sha})",
            manifest.elf_sha256
        ));
    }

    verify_desktop_entry(pkg_root, &manifest)?;

    // Verify every declared native sidecar library before consulting release identity.
    let mut seen_native_libs = BTreeSet::new();
    for lib in &manifest.native_libs {
        let rel_lib = validate_safe_native_lib_rel_path(&lib.path)?;
        if !seen_native_libs.insert(lib.path.as_str()) {
            return Err(format!(
                "package.manifest: duplicate native_lib `{}`",
                lib.path
            ));
        }
        if lib.arch != expected_arch || lib.abi != expected_abi {
            return Err(format!(
                "package.manifest: native_lib `{}` arch/abi `{}/{}` != expected `{expected_arch}/{expected_abi}`",
                lib.path, lib.arch, lib.abi
            ));
        }
        if !is_lower_hex64(&lib.sha256) {
            return Err(format!(
                "package.manifest: native_lib `{}` has invalid sha256 `{}`",
                lib.path, lib.sha256
            ));
        }
        let lib_path = pkg_root.join(&rel_lib);
        let lib_meta = fs::symlink_metadata(&lib_path).map_err(|e| {
            format!(
                "package.manifest: missing native_lib `{}` ({e})",
                lib_path.display()
            )
        })?;
        if lib_meta.file_type().is_symlink() || !lib_meta.is_file() {
            return Err(format!(
                "package.manifest: native_lib `{}` must be a regular non-symlink file",
                lib_path.display()
            ));
        }
        let canon_lib = fs::canonicalize(&lib_path)
            .map_err(|e| format!("canonicalize {}: {e}", lib_path.display()))?;
        if !canon_lib.starts_with(&canon_root.join("lib")) {
            return Err(format!(
                "package.manifest: native_lib `{}` escapes package lib/",
                lib_path.display()
            ));
        }
        crate::rust_ui::verify_shared_library_for(&canon_lib, target.image_format()).map_err(
            |e| {
                format!(
                    "package.manifest: native_lib ELF check failed for {}: {e}",
                    lib.path
                )
            },
        )?;
        let actual_lib_sha = sha256_file(&canon_lib)?;
        if actual_lib_sha != lib.sha256 {
            return Err(format!(
                "package.manifest: native_lib `{}` sha256 mismatch (declared {}, actual {actual_lib_sha})",
                lib.path, lib.sha256
            ));
        }
    }

    if let Some(rel) = expected {
        if rel.schema != RELEASE_IDENTITY_SCHEMA {
            return Err(format!(
                "package.release: unsupported schema `{}`",
                rel.schema
            ));
        }
        if rel.arch != expected_arch || rel.abi != expected_abi {
            return Err(format!(
                "package.release: target mismatch (expected `{expected_arch}`/`{expected_abi}`, got `{}`/`{}`)",
                rel.arch, rel.abi
            ));
        }
        let expected_sig = target.release_signature_status();
        if rel.signature_status != expected_sig {
            return Err(format!(
                "package.release: signature_status mismatch (expected `{expected_sig}`, got `{}`)",
                rel.signature_status
            ));
        }
        let actual_manifest_sha = sha256_hex(&manifest_bytes);
        if actual_manifest_sha != rel.manifest_sha256 {
            return Err(format!(
                "package.release: manifest_sha256 mismatch (expected {}, actual {actual_manifest_sha})",
                rel.manifest_sha256
            ));
        }
        if manifest.app_id != rel.app_id {
            return Err(format!(
                "package.release: app_id mismatch (expected `{}`, actual `{}`)",
                rel.app_id, manifest.app_id
            ));
        }
        if manifest.source_sha256 != rel.source_sha256 {
            return Err(format!(
                "package.release: source_sha256 mismatch (expected {}, actual {})",
                rel.source_sha256, manifest.source_sha256
            ));
        }
        if manifest.elf_sha256 != rel.elf_sha256 {
            return Err(format!(
                "package.release: elf_sha256 mismatch (expected {}, actual {})",
                rel.elf_sha256, manifest.elf_sha256
            ));
        }
        if manifest.entry != rel.entry
            || manifest.arch != rel.arch
            || manifest.abi != rel.abi
            || manifest.render_modes != rel.render_modes
            || manifest.services != rel.services
            || manifest.native_libs != rel.native_libs
        {
            return Err("package.release: package metadata diverges from approved release".to_string());
        }
    }

    Ok(manifest)
}

/// Assemble a complete staged package directory from a compiled ELF binary and
/// a `BuildRecord`, returning the serialized `PackageManifest` and `ReleaseIdentity`.
pub fn stage_package_dir(
    staging_dir: &Path,
    app_id: &str,
    elf_path: &Path,
    build_record: &BuildRecord,
) -> Result<(PackageManifest, ReleaseIdentity), String> {
    stage_package_dir_for_target(
        staging_dir,
        app_id,
        elf_path,
        build_record,
        PackageTarget::AunixX86_64,
    )
}

pub fn stage_package_dir_for_target(
    staging_dir: &Path,
    app_id: &str,
    elf_path: &Path,
    build_record: &BuildRecord,
    target: PackageTarget,
) -> Result<(PackageManifest, ReleaseIdentity), String> {
    stage_package_dir_for_target_with_libs(staging_dir, app_id, elf_path, build_record, target, &[])
}

pub fn stage_package_dir_for_target_with_libs(
    staging_dir: &Path,
    app_id: &str,
    elf_path: &Path,
    build_record: &BuildRecord,
    target: PackageTarget,
    native_lib_specs: &[(NativeLibEntry, PathBuf)],
) -> Result<(PackageManifest, ReleaseIdentity), String> {
    validate_app_id(app_id)?;
    if build_record.app_id != app_id {
        return Err(format!(
            "package.stage: build_record app_id `{}` != `{app_id}`",
            build_record.app_id
        ));
    }
    if build_record.arch != target.arch() || build_record.abi != target.abi() {
        return Err(format!(
            "package.stage: build_record target `{}`/`{}` != `{}`/`{}`",
            build_record.arch,
            build_record.abi,
            target.arch(),
            target.abi()
        ));
    }
    crate::rust_ui::verify_publishable_image_for(elf_path, target.image_format())
        .map_err(|e| format!("package.stage: ELF verification failed: {e}"))?;

    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir)
            .map_err(|e| format!("clean staging {}: {e}", staging_dir.display()))?;
    }
    let bin_name = bin_name_for_app(app_id);
    let bin_dir = staging_dir.join("bin");
    let apps_dir = staging_dir.join("share").join("applications");
    fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("create {}: {e}", bin_dir.display()))?;
    fs::create_dir_all(&apps_dir)
        .map_err(|e| format!("create {}: {e}", apps_dir.display()))?;

    let staged_elf = bin_dir.join(&bin_name);
    fs::copy(elf_path, &staged_elf)
        .map_err(|e| format!("copy ELF to {}: {e}", staged_elf.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = fs::set_permissions(&staged_elf, fs::Permissions::from_mode(0o755));
    }
    let elf_sha256 = sha256_file(&staged_elf)?;

    let desktop_content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name={app_id}\n\
         Exec={bin_name}\n\
         Terminal=false\n\
         X-AutoOS-AppId={app_id}\n\
         X-AutoOS-Engine=a2r\n"
    );
    fs::write(apps_dir.join(format!("{bin_name}.desktop")), desktop_content)
        .map_err(|e| format!("write desktop entry: {e}"))?;

    let mut native_libs: Vec<NativeLibEntry> = Vec::new();
    let mut seen_rel = BTreeSet::new();
    for (entry, src_path) in native_lib_specs {
        let rel = validate_safe_native_lib_rel_path(&entry.path)?;
        if !seen_rel.insert(entry.path.as_str()) {
            return Err(format!(
                "package.stage: duplicate native_lib `{}`",
                entry.path
            ));
        }
        let dst = staging_dir.join(&rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        fs::copy(src_path, &dst)
            .map_err(|e| format!("copy native_lib {} -> {}: {e}", src_path.display(), dst.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o555));
        }
        let actual_sha = sha256_file(&dst)?;
        if actual_sha != entry.sha256 {
            return Err(format!(
                "package.stage: native_lib `{}` changed during staging (expected {}, actual {actual_sha})",
                entry.path, entry.sha256
            ));
        }
        native_libs.push(entry.clone());
    }
    if !build_record.native_libs.is_empty() && build_record.native_libs != native_libs {
        return Err(format!(
            "package.stage: staged native_libs {:?} do not match build_record native_libs {:?}",
            native_libs, build_record.native_libs
        ));
    }

    let manifest = PackageManifest {
        schema: PACKAGE_MANIFEST_SCHEMA.to_string(),
        app_id: app_id.to_string(),
        engine: PACKAGE_ENGINE_A2R.to_string(),
        entry: format!("bin/{bin_name}"),
        arch: target.arch().to_string(),
        abi: target.abi().to_string(),
        render_modes: vec!["independent".to_string(), "rq".to_string()],
        services: build_record.services.clone(),
        source_sha256: build_record.source_sha256.clone(),
        elf_sha256,
        native_libs,
    };
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|e| format!("serialize manifest: {e}"))?;
    fs::write(staging_dir.join("package-manifest.json"), &manifest_bytes)
        .map_err(|e| format!("write package-manifest.json: {e}"))?;
    let manifest_sha256 = sha256_hex(&manifest_bytes);

    let release = ReleaseIdentity {
        schema: RELEASE_IDENTITY_SCHEMA.to_string(),
        app_id: manifest.app_id.clone(),
        manifest_sha256,
        source_sha256: manifest.source_sha256.clone(),
        elf_sha256: manifest.elf_sha256.clone(),
        entry: manifest.entry.clone(),
        arch: manifest.arch.clone(),
        abi: manifest.abi.clone(),
        render_modes: manifest.render_modes.clone(),
        services: manifest.services.clone(),
        native_libs: manifest.native_libs.clone(),
        signature_status: target.release_signature_status().to_string(),
    };

    verify_package_dir_for_target(staging_dir, Some(&release), target)?;
    Ok((manifest, release))
}

/// Atomically promote `staging_dir` -> `target_dir` after full verification.
/// On any failure (including injected `verify` or `promote` faults), the prior
/// `target_dir` is preserved or restored byte-for-byte.
pub fn promote_package_atomic(
    staging_dir: &Path,
    target_dir: &Path,
    expected: Option<&ReleaseIdentity>,
    inject_fail: Option<&str>,
) -> Result<(), String> {
    promote_package_atomic_for_target(
        staging_dir,
        target_dir,
        expected,
        inject_fail,
        PackageTarget::AunixX86_64,
    )
}

pub fn promote_package_atomic_for_target(
    staging_dir: &Path,
    target_dir: &Path,
    expected: Option<&ReleaseIdentity>,
    inject_fail: Option<&str>,
    target: PackageTarget,
) -> Result<(), String> {
    if inject_fail == Some("verify") {
        return Err(format!(
            "package.promote: injected verify failure before swap (staging preserved at {})",
            staging_dir.display()
        ));
    }
    verify_package_dir_for_target(staging_dir, expected, target)?;

    if let Some(parent) = target_dir.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create target parent {}: {e}", parent.display()))?;
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let backup_dir = target_dir.with_file_name(format!(
        ".{}.backup-{}-{stamp}",
        target_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("pkg"),
        std::process::id()
    ));

    let had_prior = target_dir.exists();
    if had_prior {
        fs::rename(target_dir, &backup_dir).map_err(|e| {
            format!(
                "package.promote: backup existing {} -> {}: {e}",
                target_dir.display(),
                backup_dir.display()
            )
        })?;
    }

    if inject_fail == Some("promote") {
        let mut restore_note = String::new();
        if had_prior {
            if let Err(re) = fs::rename(&backup_dir, target_dir) {
                restore_note = format!("; restore backup {} failed: {re}", backup_dir.display());
            }
        }
        return Err(format!(
            "package.promote: injected promote failure (staging retained at {}{restore_note})",
            staging_dir.display()
        ));
    }

    if let Err(e) = fs::rename(staging_dir, target_dir) {
        let mut restore_note = String::new();
        if had_prior {
            if let Err(re) = fs::rename(&backup_dir, target_dir) {
                restore_note = format!("; restore backup {} failed: {re}", backup_dir.display());
            }
        }
        return Err(format!(
            "package.promote: rename {} -> {}: {e} (staging retained at {}{restore_note})",
            staging_dir.display(),
            target_dir.display(),
            staging_dir.display()
        ));
    }

    if had_prior {
        if let Err(e) = fs::remove_dir_all(&backup_dir) {
            return Err(format!(
                "package.promote: promoted {} but cleanup of backup {} failed: {e}",
                target_dir.display(),
                backup_dir.display()
            ));
        }
    }
    Ok(())
}

/// Stage, verify, swap `target_dir`, and atomically publish `release_out`.
/// On any failure (including injected `verify`, `promote`, or `release` faults),
/// both prior `target_dir` and prior `release_out` are preserved or restored.
#[allow(clippy::too_many_arguments)]
pub fn finalize_package_atomic_for_target(
    staging_dir: &Path,
    target_dir: &Path,
    release_out: &Path,
    app_id: &str,
    elf_path: &Path,
    build_record: &BuildRecord,
    inject_fail: Option<&str>,
    target: PackageTarget,
) -> Result<(PackageManifest, ReleaseIdentity), String> {
    finalize_package_atomic_for_target_with_libs(
        staging_dir,
        target_dir,
        release_out,
        app_id,
        elf_path,
        build_record,
        inject_fail,
        target,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
pub fn finalize_package_atomic_for_target_with_libs(
    staging_dir: &Path,
    target_dir: &Path,
    release_out: &Path,
    app_id: &str,
    elf_path: &Path,
    build_record: &BuildRecord,
    inject_fail: Option<&str>,
    target: PackageTarget,
    native_lib_specs: &[(NativeLibEntry, PathBuf)],
) -> Result<(PackageManifest, ReleaseIdentity), String> {
    let (manifest, release) = stage_package_dir_for_target_with_libs(
        staging_dir,
        app_id,
        elf_path,
        build_record,
        target,
        native_lib_specs,
    )?;

    if inject_fail == Some("verify") {
        return Err(format!(
            "package.promote: injected verify failure before swap (staging preserved at {})",
            staging_dir.display()
        ));
    }
    verify_package_dir_for_target(staging_dir, Some(&release), target)?;

    if let Some(parent) = target_dir.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create target parent {}: {e}", parent.display()))?;
    }
    let release_parent = release_out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(release_parent)
        .map_err(|e| format!("create {}: {e}", release_parent.display()))?;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let backup_dir = target_dir.with_file_name(format!(
        ".{}.backup-{pid}-{stamp}",
        target_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("pkg")
    ));
    let release_tmp = release_parent.join(format!(
        ".{}.tmp-{pid}-{stamp}",
        release_out
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("release.json")
    ));
    let release_bytes =
        serde_json::to_vec_pretty(&release).map_err(|e| format!("serialize release: {e}"))?;
    fs::write(&release_tmp, &release_bytes)
        .map_err(|e| format!("write {}: {e}", release_tmp.display()))?;

    let had_prior = target_dir.exists();
    if had_prior {
        if let Err(e) = fs::rename(target_dir, &backup_dir) {
            let _ = fs::remove_file(&release_tmp);
            return Err(format!(
                "package.promote: backup existing {} -> {}: {e}",
                target_dir.display(),
                backup_dir.display()
            ));
        }
    }

    if inject_fail == Some("promote") {
        let _ = fs::remove_file(&release_tmp);
        let mut restore_note = String::new();
        if had_prior {
            if let Err(re) = fs::rename(&backup_dir, target_dir) {
                restore_note = format!("; restore backup {} failed: {re}", backup_dir.display());
            }
        }
        return Err(format!(
            "package.promote: injected promote failure (staging retained at {}{restore_note})",
            staging_dir.display()
        ));
    }

    if let Err(e) = fs::rename(staging_dir, target_dir) {
        let _ = fs::remove_file(&release_tmp);
        let mut restore_note = String::new();
        if had_prior {
            if let Err(re) = fs::rename(&backup_dir, target_dir) {
                restore_note = format!("; restore backup {} failed: {re}", backup_dir.display());
            }
        }
        return Err(format!(
            "package.promote: rename {} -> {}: {e} (staging retained at {}{restore_note})",
            staging_dir.display(),
            target_dir.display(),
            staging_dir.display()
        ));
    }

    let rollback_target = |reason: String| -> String {
        let _ = fs::remove_file(&release_tmp);
        let mut restore_note = String::new();
        if had_prior {
            if let Err(re) = fs::remove_dir_all(target_dir) {
                restore_note.push_str(&format!("; remove new target failed: {re}"));
            }
            if let Err(re) = fs::rename(&backup_dir, target_dir) {
                restore_note.push_str(&format!("; restore backup {} failed: {re}", backup_dir.display()));
            }
        } else if let Err(re) = fs::remove_dir_all(target_dir) {
            restore_note.push_str(&format!("; cleanup new target failed: {re}"));
        }
        format!("{reason}{restore_note}")
    };

    if inject_fail == Some("release") {
        return Err(rollback_target(
            "package.release: injected release write failure; target rolled back".to_string(),
        ));
    }
    if let Err(e) = fs::rename(&release_tmp, release_out) {
        return Err(rollback_target(format!(
            "package.release: rename {} -> {}: {e}; target rolled back",
            release_tmp.display(),
            release_out.display()
        )));
    }

    if had_prior {
        if let Err(e) = fs::remove_dir_all(&backup_dir) {
            return Err(format!(
                "package.promote: promoted {} but cleanup of backup {} failed: {e}",
                target_dir.display(),
                backup_dir.display()
            ));
        }
    }
    Ok((manifest, release))
}

// ---------------------------------------------------------------------------
// Checked ACE A2R Static App Emitter (feature = "ace-vue")
// ---------------------------------------------------------------------------

#[cfg(feature = "ace-vue")]
fn blank_use_lines(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("use ") {
            for ch in line.chars() {
                out.push(if ch == '\n' || ch == '\r' { ch } else { ' ' });
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

#[cfg(feature = "ace-vue")]
fn collect_front_at_files(front_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![front_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
            .map_err(|e| format!("read {}: {e}", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|s| s.to_str()) == Some("at")
                && !matches!(
                    p.file_name().and_then(|s| s.to_str()),
                    Some("package.at" | "pac.at")
                )
            {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(feature = "ace-vue")]
fn rust_ident(raw: &str) -> String {
    let mut s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if s.is_empty() || s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    s
}

#[cfg(feature = "ace-vue")]
fn msg_variant_name(idx: usize, raw: &str) -> String {
    format!("H{idx}_{}", rust_ident(raw))
}

#[cfg(feature = "ace-vue")]
fn render_view_node_rust(
    node: &auto_ui_runtime::ui::ace_a2r_guest::CheckedViewNode,
    msg_variants: &BTreeMap<String, String>,
    depth: usize,
) -> Result<String, String> {
    use auto_ui_runtime::ui::ace_a2r_guest::CheckedViewNode;
    let pad = "    ".repeat(depth);
    match node {
        CheckedViewNode::Text { leaf_index, style } => {
            let content_expr = format!(
                "self.texts.get({leaf_index}).cloned().unwrap_or_default()"
            );
            if let Some(st) = style {
                Ok(format!(
                    "{pad}View::Text {{\n\
                     {pad}    content: {content_expr},\n\
                     {pad}    style: Style::parse({st:?}).ok(),\n\
                     {pad}    selectable: false,\n\
                     {pad}}}"
                ))
            } else {
                Ok(format!("{pad}View::text({content_expr})"))
            }
        }
        CheckedViewNode::Button { label, msg, style } => {
            let variant = msg_variants.get(msg).ok_or_else(|| {
                format!("a2r.emit: button `{label}` references missing ACE handler `{msg}`")
            })?;
            let st_expr = match style {
                Some(st) => format!("Style::parse({st:?}).ok()"),
                None => "None".to_string(),
            };
            Ok(format!(
                "{pad}View::Button {{\n\
                 {pad}    disabled: false,\n\
                 {pad}    keyboard: None,\n\
                 {pad}    label: {label:?}.to_string(),\n\
                 {pad}    onclick: Msg::{variant},\n\
                 {pad}    style: {st_expr},\n\
                 {pad}    on_right_click: None,\n\
                 {pad}    content: None,\n\
                 {pad}}}"
            ))
        }
        CheckedViewNode::Col { style, children }
        | CheckedViewNode::Row { style, children }
        | CheckedViewNode::Center { style, children } => {
            let ctor = match node {
                CheckedViewNode::Row { .. } => "View::row()",
                _ => "View::col()",
            };
            let mut expr = format!("{pad}{ctor}");
            if let Some(st) = style {
                expr.push_str(&format!(".with_style(Style::parse({st:?}).unwrap_or_default())"));
            } else if matches!(node, CheckedViewNode::Center { .. }) {
                expr.push_str(".with_style(Style::parse(\"items-center justify-center\").unwrap_or_default())");
            }
            for child in children {
                let child_src = render_view_node_rust(child, msg_variants, depth + 1)?;
                expr.push_str(&format!("\n{pad}    .child(\n{child_src}\n{pad}    )"));
            }
            expr.push_str(&format!("\n{pad}    .build()"));
            Ok(expr)
        }
    }
}

#[cfg(feature = "ace-vue")]
fn collect_button_msg_pairs(
    nodes: &[auto_ui_runtime::ui::ace_a2r_guest::CheckedViewNode],
    out: &mut Vec<(String, String)>,
) {
    use auto_ui_runtime::ui::ace_a2r_guest::CheckedViewNode;
    for node in nodes {
        match node {
            CheckedViewNode::Button { label, msg, .. } => {
                out.push((label.clone(), msg.clone()));
            }
            CheckedViewNode::Col { children, .. }
            | CheckedViewNode::Row { children, .. }
            | CheckedViewNode::Center { children, .. } => {
                collect_button_msg_pairs(children, out);
            }
            CheckedViewNode::Text { .. } => {}
        }
    }
}

#[cfg(feature = "ace-vue")]
fn rewrite_workspace_patches(workspace_root: &Path) -> Result<String, String> {
    let ws_toml_path = workspace_root.join("Cargo.toml");
    let text = fs::read_to_string(&ws_toml_path)
        .map_err(|e| format!("read {}: {e}", ws_toml_path.display()))?;
    let parsed: toml::Value =
        text.parse().map_err(|e| format!("parse {}: {e}", ws_toml_path.display()))?;
    let Some(patch_tbl) = parsed
        .get("patch")
        .and_then(|p| p.get("crates-io"))
        .and_then(|t| t.as_table())
    else {
        return Ok(String::new());
    };
    let mut section = String::from("[patch.crates-io]\n");
    for (name, val) in patch_tbl {
        if let Some(rel) = val.get("path").and_then(|v| v.as_str()) {
            let abs = workspace_root
                .join(rel)
                .to_string_lossy()
                .replace('\\', "/");
            section.push_str(&format!("{name} = {{ path = {abs:?} }}\n"));
        }
    }
    Ok(section)
}

#[cfg(feature = "ace-vue")]
struct CompiledA2rUnit {
    source_sha256: String,
    lib_rs: String,
    entries_json: serde_json::Value,
    cells_json: serde_json::Value,
    view_plan: auto_ui_runtime::ui::ace_a2r_guest::CheckedViewPlan,
}

#[cfg(feature = "ace-vue")]
fn compile_checked_project_to_a2r(project_dir: &Path) -> Result<CompiledA2rUnit, String> {
    use auto_ui_runtime::ui::ace_a2r_guest::{
        emit_module_source, emit_package_module_source_from_specs, extract_checked_view_plan,
    };
    use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;

    let front_dir = project_dir.join("src").join("front");
    let at_files = collect_front_at_files(&front_dir)?;
    let app_path = front_dir.join("app.at");
    let entry_path = if app_path.is_file() {
        app_path
    } else {
        at_files
            .first()
            .cloned()
            .ok_or_else(|| format!("a2r.emit: no .at entry under {}", front_dir.display()))?
    };
    let raw_app = fs::read_to_string(&entry_path)
        .map_err(|e| format!("read {}: {e}", entry_path.display()))?;

    if at_files.len() == 1 {
        let prepared = prepare_component_source(project_dir, &raw_app)
            .map_err(|e| format!("a2r.source-prep: {e}"))?;
        let emitted = emit_module_source(&prepared.source, &entry_path.to_string_lossy())?;
        let view_plan = extract_checked_view_plan(&prepared.source)?;
        Ok(CompiledA2rUnit {
            source_sha256: emitted.source_sha256,
            lib_rs: emitted.lib_rs,
            entries_json: emitted.entries_json,
            cells_json: emitted.cells_json,
            view_plan,
        })
    } else {
        let mut specs = Vec::with_capacity(at_files.len());
        for file in &at_files {
            let src =
                fs::read_to_string(file).map_err(|e| format!("read {}: {e}", file.display()))?;
            if file == &entry_path {
                specs.push(("app".to_string(), "1.0.0".to_string(), "app".to_string(), src));
            } else {
                let stem = file
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unit")
                    .to_string();
                specs.push((stem.clone(), "1.0.0".to_string(), stem, src));
            }
        }
        let emitted = emit_package_module_source_from_specs(&specs, "app::app")?;
        let prepped_for_view = blank_use_lines(&raw_app);
        let view_plan = extract_checked_view_plan(&prepped_for_view)?;
        Ok(CompiledA2rUnit {
            source_sha256: emitted.source_sha256,
            lib_rs: emitted.lib_rs,
            entries_json: emitted.entries_json,
            cells_json: emitted.cells_json,
            view_plan,
        })
    }
}

/// Emit the standalone checked ACE A2R Linux app crate (`out_crate_dir`):
/// - `a2r_biz/` containing the verbatim ACE `ace-a2x-rust` output (`lib.rs`)
/// - `src/main.rs` linking `a2r_biz` statically and serving `--render-mode`,
///   `bind` keyboard shortcuts, XDG persistence, service HTTP, and `--trace-script`.
/// - `source-manifest.txt` and `build-record.json`.
#[cfg(feature = "ace-vue")]
pub fn emit_checked_a2r_linux_crate(
    project_dir: &Path,
    app_id: &str,
    out_crate_dir: &Path,
    services: &[String],
    workspace_root: &Path,
) -> Result<BuildRecord, String> {
    emit_checked_a2r_linux_crate_for_target(
        project_dir,
        app_id,
        out_crate_dir,
        services,
        workspace_root,
        PackageTarget::AunixX86_64,
    )
}

#[cfg(feature = "ace-vue")]
pub fn emit_checked_a2r_linux_crate_for_target(
    project_dir: &Path,
    app_id: &str,
    out_crate_dir: &Path,
    services: &[String],
    workspace_root: &Path,
    target: PackageTarget,
) -> Result<BuildRecord, String> {
    validate_app_id(app_id)?;
    let mut seen_services = BTreeSet::new();
    for svc in services {
        if svc.is_empty()
            || !svc
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
        {
            return Err(format!("a2r.emit: invalid service id `{svc}`"));
        }
        if !seen_services.insert(svc.as_str()) {
            return Err(format!("a2r.emit: duplicate service id `{svc}`"));
        }
    }

    let source_manifest = collect_canonical_source_manifest(project_dir)?;
    let compiled = compile_checked_project_to_a2r(project_dir)?;
    let _entry_unit_sha = compiled.source_sha256;
    let a2r_lib_rs_sha256 = sha256_hex(compiled.lib_rs.as_bytes());

    let mut handlers: Vec<HandlerTraceEntry> = Vec::new();
    let mut text_symbols: Vec<String> = Vec::new();
    for row in compiled.entries_json.as_array().into_iter().flatten() {
        let kind = row["kind"].as_str().unwrap_or("");
        let ordinal = row["ordinal"].as_u64().unwrap_or(0) as u32;
        let symbol = row["symbol"].as_str().unwrap_or("").to_string();
        let def_id = row["def_id"].as_str().unwrap_or("").to_string();
        if kind == "handler" {
            let msg = row["msg"].as_str().unwrap_or("").to_string();
            let params: Vec<String> = row["params"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            handlers.push(HandlerTraceEntry {
                ordinal,
                msg,
                symbol,
                def_id,
                params,
            });
        } else if kind == "text" {
            text_symbols.push(symbol);
        }
    }

    let mut cells: Vec<CellTraceEntry> = Vec::new();
    for row in compiled.cells_json.as_array().into_iter().flatten() {
        cells.push(CellTraceEntry {
            name: row["name"].as_str().unwrap_or("").to_string(),
            ty: row["type"].as_str().unwrap_or("").to_string(),
            width: row["width"].as_u64().unwrap_or(0) as u32,
            symbol: row["symbol"].as_str().unwrap_or("").to_string(),
        });
    }

    // Build Msg variant map strictly for 0-param handlers (clicks / bind shortcuts)
    let mut msg_variants = BTreeMap::new();
    let mut variant_rows = Vec::new();
    for (idx, h) in handlers.iter().enumerate() {
        if !h.params.is_empty() {
            continue;
        }
        let variant = msg_variant_name(idx, &h.msg);
        msg_variants.insert(h.msg.clone(), variant.clone());
        variant_rows.push((variant, h));
    }
    if variant_rows.is_empty() {
        variant_rows.push((
            "H0_Noop".to_string(),
            handlers.first().ok_or_else(|| {
                "a2r.emit: checked component must declare at least one handler or init".to_string()
            })?,
        ));
    }

    let mut root_views = Vec::new();
    for node in &compiled.view_plan.root_items {
        root_views.push(render_view_node_rust(node, &msg_variants, 3)?);
    }
    let root_view_expr = if root_views.len() == 1 {
        root_views.remove(0)
    } else {
        let mut s = String::from("View::col()\n");
        for v in root_views {
            s.push_str(&format!("            .child(\n{v}\n            )\n"));
        }
        s.push_str("            .build()");
        s
    };

    let mut button_pairs = Vec::new();
    collect_button_msg_pairs(&compiled.view_plan.root_items, &mut button_pairs);

    // Optional official theme package embedding
    let (theme_pkg_static, has_theme_pkg) =
        match crate::rust_ui::embed_theme_package_data(project_dir, "CheckedA2rApp") {
            Ok((stat, _)) => {
                let present = !stat.is_empty();
                (stat, present)
            }
            Err(e) => return Err(format!("a2r.emit: {e}")),
        };

    // Match the checked AV canvas. Without a semantic root, Iced paints its
    // own system background around the controls even after a design change.
    let root_view_expr = if has_theme_pkg && compiled.view_plan.theme_field.is_some() {
        format!(
            "View::col().style(\"w-full h-full bg-background text-foreground\").child(\n{root_view_expr}\n).build()"
        )
    } else {
        root_view_expr
    };

    // Emit extern "C" block linking statically into `a2r_biz`
    let mut extern_fns = String::new();
    for (idx, h) in handlers.iter().enumerate() {
        if h.params.is_empty() {
            let sym = &h.symbol;
            extern_fns.push_str(&format!(
                "    #[link_name = {sym:?}]\n    fn a2r_call_{idx}() -> i32;\n"
            ));
        }
    }
    for (idx, c) in cells.iter().enumerate() {
        let sym = &c.symbol;
        if c.width == 16 && matches!(c.ty.as_str(), "str" | "Str" | "text") {
            extern_fns.push_str(&format!(
                "    #[link_name = {sym:?}]\n    fn a2r_cell_{idx}(out: *mut u8, cap: i32) -> i32;\n"
            ));
        } else {
            extern_fns.push_str(&format!(
                "    #[link_name = {sym:?}]\n    fn a2r_cell_{idx}() -> i64;\n"
            ));
        }
    }
    for (idx, sym) in text_symbols.iter().enumerate() {
        extern_fns.push_str(&format!(
            "    #[link_name = {sym:?}]\n    fn a2r_text_{idx}(out: *mut u8, cap: i32) -> i32;\n"
        ));
    }

    let mut enum_variants = String::new();
    let mut dispatch_arms = String::new();
    let mut by_msg_arms = String::new();
    for (idx, h) in handlers.iter().enumerate() {
        if !h.params.is_empty() {
            continue;
        }
        let var = msg_variant_name(idx, &h.msg);
        let msg_name = &h.msg;
        let sym = &h.symbol;
        let def_id = &h.def_id;
        enum_variants.push_str(&format!("    {var},\n"));
        dispatch_arms.push_str(&format!(
            "            Msg::{var} => ({msg_name:?}, {sym:?}, {def_id:?}, unsafe {{ a2r_call_{idx}() }}),\n"
        ));
        by_msg_arms.push_str(&format!("        {msg_name:?} => Some(Msg::{var}),\n"));
    }

    let mut cell_reads = String::new();
    let mut state_snapshot_inserts = String::new();
    let mut state_json_fields = String::new();
    let mut theme_sync = String::new();
    for (idx, c) in cells.iter().enumerate() {
        let cname = &c.name;
        if c.width == 16 && matches!(c.ty.as_str(), "str" | "Str" | "text") {
            cell_reads.push_str(&format!(
                "        self.str_cells.insert({cname:?}.to_string(), unsafe {{ read_a2r_bytes(|p, n| a2r_cell_{idx}(p, n)) }}?);\n"
            ));
            state_snapshot_inserts.push_str(&format!(
                "        if let Some(v) = self.str_cells.get({cname:?}) {{ map.insert({cname:?}.to_string(), auto_ui_runtime::ui::auto_val::Value::Str(v.as_str().into())); }}\n"
            ));
            state_json_fields.push_str(&format!(
                "        if let Some(v) = self.str_cells.get({cname:?}) {{ state_obj.insert({cname:?}.to_string(), serde_json::json!(v)); }}\n"
            ));
            if compiled.view_plan.theme_field.as_deref() == Some(cname.as_str()) {
                theme_sync.push_str(&format!(
                    "        if let Some(name) = self.str_cells.get({cname:?}) {{\n\
                     \x20           if let Some(tree) = auto_ui_runtime::ui::style::theme::lookup_theme_tree(name) {{\n\
                     \x20               let _ = auto_ui_runtime::ui::style::theme::set_theme_tree(tree);\n\
                     \x20           }}\n\
                     \x20       }}\n"
                ));
            }
        } else if c.width == 1 && c.ty == "bool" {
            cell_reads.push_str(&format!(
                "        self.bool_cells.insert({cname:?}.to_string(), unsafe {{ a2r_cell_{idx}() }} != 0);\n"
            ));
            state_snapshot_inserts.push_str(&format!(
                "        if let Some(v) = self.bool_cells.get({cname:?}) {{ map.insert({cname:?}.to_string(), auto_ui_runtime::ui::auto_val::Value::Bool(*v)); }}\n"
            ));
            state_json_fields.push_str(&format!(
                "        if let Some(v) = self.bool_cells.get({cname:?}) {{ state_obj.insert({cname:?}.to_string(), serde_json::json!(*v)); }}\n"
            ));
            if compiled.view_plan.dark_mode_field.as_deref() == Some(cname.as_str()) {
                theme_sync.push_str(&format!(
                    "        if let Some(dark) = self.bool_cells.get({cname:?}) {{\n\
                     \x20           auto_ui_runtime::ui::style::theme::set_dark_mode(*dark);\n\
                     \x20       }}\n"
                ));
            }
        } else {
            cell_reads.push_str(&format!(
                "        self.int_cells.insert({cname:?}.to_string(), unsafe {{ a2r_cell_{idx}() }} as i32);\n"
            ));
            state_snapshot_inserts.push_str(&format!(
                "        if let Some(v) = self.int_cells.get({cname:?}) {{ map.insert({cname:?}.to_string(), auto_ui_runtime::ui::auto_val::Value::Int(*v)); }}\n"
            ));
            state_json_fields.push_str(&format!(
                "        if let Some(v) = self.int_cells.get({cname:?}) {{ state_obj.insert({cname:?}.to_string(), serde_json::json!(*v)); }}\n"
            ));
        }
    }

    let mut text_reads = String::new();
    for idx in 0..text_symbols.len() {
        text_reads.push_str(&format!(
            "        self.texts.push(unsafe {{ read_a2r_bytes(|p, n| a2r_text_{idx}(p, n)) }}?);\n"
        ));
    }

    let mut button_lookup = String::new();
    for (label, msg) in &button_pairs {
        button_lookup.push_str(&format!("        ({label:?}, {msg:?}),\n"));
    }

    let mut shortcut_entries = String::new();
    for (key, msg) in &compiled.view_plan.shortcuts {
        shortcut_entries.push_str(&format!("        ({key:?}, {msg:?}),\n"));
    }

    let (pac_window, pac_title) = {
        let pac_path = project_dir.join("pac.at");
        if pac_path.is_file() {
            let src = crate::rust_ui::PacSource::legacy();
            (src.window_env(&pac_path), src.title_env(&pac_path))
        } else {
            (None, None)
        }
    };
    let mut env_inits = String::new();
    if let Some(win) = pac_window {
        env_inits.push_str(&format!(
            "    if std::env::var(\"AUTO_VM_WINDOW\").is_err() {{\n\
             \x20       std::env::set_var(\"AUTO_VM_WINDOW\", {win:?});\n\
             \x20   }}\n"
        ));
    }
    if let Some(title) = pac_title {
        env_inits.push_str(&format!(
            "    if std::env::var(\"AUTO_VM_TITLE\").is_err() {{\n\
             \x20       std::env::set_var(\"AUTO_VM_TITLE\", {title:?});\n\
             \x20   }}\n"
        ));
    }

    let host_struct_src = if has_theme_pkg {
        r#"#[derive(Debug)]
struct CheckedA2rHost(auto_ui_runtime::ui::desktop_protocol::native_theme_carrier::NativeThemeCarrier<CheckedA2rApp>);

impl Default for CheckedA2rHost {
    fn default() -> Self {
        let carrier = auto_ui_runtime::ui::desktop_protocol::native_theme_carrier::NativeThemeCarrier::from_package(
            &__EMBEDDED_THEME_PKG,
            CheckedA2rApp::default,
        )
        .expect("embedded theme package failed");
        Self(carrier)
    }
}

impl Component for CheckedA2rHost {
    type Msg = Msg;

    fn key_bindings(&self) -> HashMap<String, String> {
        self.0.key_bindings()
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        self.0.key_message(key)
    }

    fn state_snapshot(&self) -> HashMap<String, auto_ui_runtime::ui::auto_val::Value> {
        self.0.state_snapshot()
    }

    fn on(&mut self, msg: Self::Msg) {
        self.0.on(msg);
    }

    fn view(&self) -> View<Self::Msg> {
        self.0.view()
    }

    fn theme_capable(&self) -> bool {
        self.0.theme_capable()
    }

    fn on_theme_policy(
        &mut self,
        snap: &auto_ui_runtime::ui::theme_policy::PolicySnapshot,
    ) -> Result<(), String> {
        self.0.on_theme_policy(snap)
    }

    fn theme_policy_status(&self) -> Option<(String, String)> {
        self.0.theme_policy_status()
    }
}"#
    } else {
        r#"#[derive(Debug, Default)]
struct CheckedA2rHost(CheckedA2rApp);

impl Component for CheckedA2rHost {
    type Msg = Msg;

    fn key_bindings(&self) -> HashMap<String, String> {
        self.0.key_bindings()
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        self.0.key_message(key)
    }

    fn state_snapshot(&self) -> HashMap<String, auto_ui_runtime::ui::auto_val::Value> {
        self.0.state_snapshot()
    }

    fn on(&mut self, msg: Self::Msg) {
        self.0.on(msg);
    }

    fn view(&self) -> View<Self::Msg> {
        self.0.view()
    }
}"#
    };

    let requires_services = !services.is_empty();
    let bin_name = bin_name_for_app(app_id);

    let main_rs = format!(
        r#"// AUTO-GENERATED by auto-ui-tools (PLAN-251 Checked ACE A2R Linux App) — DO NOT EDIT.
// App ID: {app_id} | source_sha256: {source_sha256} | a2r_lib_rs_sha256: {a2r_lib_rs_sha256}

use a2r_biz as _;
use auto_ui_runtime::ui::{{Component, Style, View}};
use std::collections::{{BTreeMap, HashMap}};
use std::io::{{Read as _, Write as _}};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

const APP_ID: &str = {app_id:?};
const SOURCE_SHA256: &str = {source_sha256:?};
const A2R_LIB_RS_SHA256: &str = {a2r_lib_rs_sha256:?};
const REQUIRES_SERVICE: bool = {requires_services};
const DECLARED_SERVICES: &[&str] = &{services:?};

{theme_pkg_static}

extern "C" {{
    #[link_name = "a2r.init.v1"]
    fn a2r_init() -> i32;
    #[link_name = "a2r.http.bind.v1"]
    fn a2r_http_bind(ctx: usize, cb: usize) -> i32;
{extern_fns}
}}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {{
{enum_variants}
}}

fn msg_by_name(name: &str) -> Option<Msg> {{
    match name {{
{by_msg_arms}
        _ => None,
    }}
}}

const BUTTON_MSGS: &[(&str, &str)] = &[
{button_lookup}
];

const SHORTCUTS: &[(&str, &str)] = &[
{shortcut_entries}
];

unsafe fn read_a2r_bytes<F>(call: F) -> Result<String, String>
where
    F: Fn(*mut u8, i32) -> i32,
{{
    let needed = call(std::ptr::null_mut(), 0);
    if needed <= i32::MIN / 2 {{
        return Err(format!("a2r string thunk failed with code {{}}", needed - i32::MIN));
    }}
    if needed == 0 {{
        return Ok(String::new());
    }}
    if needed > 0 {{
        return Err(format!("a2r string thunk protocol error: {{needed}}"));
    }}
    let mut buf = vec![0u8; (-needed) as usize];
    let written = call(buf.as_mut_ptr(), buf.len() as i32);
    if written < 0 || written as usize > buf.len() {{
        return Err(format!("a2r string thunk bounds error: {{written}}"));
    }}
    buf.truncate(written as usize);
    String::from_utf8(buf).map_err(|e| format!("a2r string utf8 error: {{e}}"))
}}

fn resolve_service_url(raw_url: &str) -> Result<String, i32> {{
    if raw_url.starts_with("http://") {{
        return Ok(raw_url.to_string());
    }}
    let base = std::env::var("AUTO_SERVICE_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .ok_or(-1101)?;
    let path = raw_url
        .strip_prefix("auto:back:")
        .unwrap_or(raw_url);
    if path.starts_with('/') {{
        Ok(format!("{{base}}{{path}}"))
    }} else {{
        Ok(format!("{{base}}/{{path}}"))
    }}
}}

fn http_request_sync(verb: &str, url: &str, body: &str) -> Result<String, i32> {{
    let resolved = resolve_service_url(url)?;
    let rest = resolved.strip_prefix("http://").ok_or(-1103)?;
    let (host_port, req_path) = match rest.find('/') {{
        Some(pos) => (&rest[..pos], &rest[pos..]),
        None => (rest, "/"),
    }};
    let method = match verb {{
        "auto.http.delete.v1" => "DELETE",
        "auto.http.post.v1" | "auto.http.post-json.v1" => "POST",
        "auto.http.put.v1" | "auto.http.put-json.v1" => "PUT",
        "auto.http.patch.v1" | "auto.http.patch-json.v1" => "PATCH",
        _ => "GET",
    }};
    let mut stream = TcpStream::connect(host_port).map_err(|_| -1107)?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut req = format!(
        "{{method}} {{req_path}} HTTP/1.1\r\nHost: {{host_port}}\r\nConnection: close\r\n"
    );
    if !body.is_empty() {{
        req.push_str(&format!("Content-Length: {{}}\r\nContent-Type: text/plain; charset=utf-8\r\n", body.len()));
    }}
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).map_err(|_| -1107)?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|_| -1107)?;
    let sep = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or(-1107)?;
    let header_text = String::from_utf8_lossy(&raw[..sep]);
    let status_code = header_text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status_code) {{
        return Err(-1107);
    }}
    String::from_utf8(raw[sep + 4..].to_vec()).map_err(|_| -1108)
}}

unsafe extern "C" fn a2r_service_http_trampoline(
    _ctx: usize,
    sym_ptr: *const u8,
    sym_len: usize,
    url_ptr: *const u8,
    url_len: usize,
    body_ptr: *const u8,
    body_len: usize,
    out_vec: *mut u8,
    write_fn: unsafe extern "C" fn(*mut u8, *const u8, usize),
) -> i32 {{
    let sym = if sym_len == 0 {{
        ""
    }} else if sym_ptr.is_null() {{
        return -1108;
    }} else {{
        match std::str::from_utf8(std::slice::from_raw_parts(sym_ptr, sym_len)) {{
            Ok(s) => s,
            Err(_) => return -1108,
        }}
    }};
    let url = if url_len == 0 {{
        ""
    }} else if url_ptr.is_null() {{
        return -1108;
    }} else {{
        match std::str::from_utf8(std::slice::from_raw_parts(url_ptr, url_len)) {{
            Ok(s) => s,
            Err(_) => return -1108,
        }}
    }};
    let body = if body_len == 0 {{
        ""
    }} else if body_ptr.is_null() {{
        return -1108;
    }} else {{
        match std::str::from_utf8(std::slice::from_raw_parts(body_ptr, body_len)) {{
            Ok(s) => s,
            Err(_) => return -1108,
        }}
    }};
    match http_request_sync(sym, url, body) {{
        Ok(reply) => {{
            write_fn(out_vec, reply.as_ptr(), reply.len());
            0
        }}
        Err(code) => code,
    }}
}}

fn xdg_dir(env_key: &str, fallback_suffix: &str) -> Option<PathBuf> {{
    if let Some(val) = std::env::var_os(env_key).filter(|v| !v.is_empty()) {{
        return Some(PathBuf::from(val).join("autoos").join(APP_ID));
    }}
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(fallback_suffix).join("autoos").join(APP_ID))
}}

#[derive(Debug)]
pub struct CheckedA2rApp {{
    int_cells: BTreeMap<String, i32>,
    bool_cells: BTreeMap<String, bool>,
    str_cells: BTreeMap<String, String>,
    texts: Vec<String>,
    a2r_dispatches: u64,
    last_error: Option<String>,
}}

impl Default for CheckedA2rApp {{
    fn default() -> Self {{
        Self::new().expect("a2r checked app init failed")
    }}
}}

impl CheckedA2rApp {{
    pub fn new() -> Result<Self, String> {{
        unsafe {{
            if REQUIRES_SERVICE || std::env::var_os("AUTO_SERVICE_URL").is_some() {{
                a2r_http_bind(1, a2r_service_http_trampoline as usize);
            }}
            let rc = a2r_init();
            if rc != 0 {{
                return Err(format!("a2r.init.v1 failed with status {{rc}}"));
            }}
        }}
        let mut app = Self {{
            int_cells: BTreeMap::new(),
            bool_cells: BTreeMap::new(),
            str_cells: BTreeMap::new(),
            texts: Vec::new(),
            a2r_dispatches: 0,
            last_error: None,
        }};
        app.sync_from_a2r()?;
        app.ensure_xdg_user_dirs();
        Ok(app)
    }}

    fn ensure_xdg_user_dirs(&self) {{
        if let Some(cfg) = xdg_dir("XDG_CONFIG_HOME", ".config") {{
            let _ = std::fs::create_dir_all(cfg);
        }}
        if let Some(data) = xdg_dir("XDG_DATA_HOME", ".local/share") {{
            let _ = std::fs::create_dir_all(data);
        }}
    }}

    fn sync_from_a2r(&mut self) -> Result<(), String> {{
{cell_reads}
        self.texts.clear();
{text_reads}
{theme_sync}
        Ok(())
    }}

    fn state_json(&self) -> serde_json::Value {{
        let mut state_obj = serde_json::Map::new();
{state_json_fields}
        serde_json::Value::Object(state_obj)
    }}

    fn dispatch_checked(&mut self, msg: Msg) -> Result<serde_json::Value, String> {{
        let (msg_name, symbol, def_id, status) = match msg {{
{dispatch_arms}
        }};
        if status != 0 {{
            let err = if REQUIRES_SERVICE && status == -1101 {{
                format!("service `{{DECLARED_SERVICES:?}}` missing/unconfigured for handler `{{msg_name}}` (AUTO_SERVICE_URL unset, status={{status}})")
            }} else {{
                format!("a2r handler `{{msg_name}}` (`{{symbol}}`) failed with status {{status}}")
            }};
            self.last_error = Some(err.clone());
            return Err(err);
        }}
        self.last_error = None;
        self.a2r_dispatches += 1;
        self.sync_from_a2r()?;
        let row = serde_json::json!({{
            "app_id": APP_ID,
            "engine": "a2r",
            "event_idx": self.a2r_dispatches,
            "msg": msg_name,
            "handler_symbol": symbol,
            "def_id": def_id,
            "a2r_lib_rs_sha256": A2R_LIB_RS_SHA256,
            "source_sha256": SOURCE_SHA256,
            "a2r_dispatches": self.a2r_dispatches,
            "state": self.state_json(),
            "texts": self.texts,
        }});
        if std::env::var_os("AUTO_A2R_TRACE").is_some() {{
            eprintln!("[a2r-trace] {{}}", row);
        }}
        Ok(row)
    }}
}}

impl Component for CheckedA2rApp {{
    type Msg = Msg;

    fn key_bindings(&self) -> HashMap<String, String> {{
        SHORTCUTS
            .iter()
            .map(|(k, m)| ((*k).to_string(), (*m).to_string()))
            .collect()
    }}

    fn key_message(&self, key: &str) -> Option<Self::Msg> {{
        SHORTCUTS
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, msg)| msg_by_name(msg))
    }}

    fn state_snapshot(&self) -> HashMap<String, auto_ui_runtime::ui::auto_val::Value> {{
        let mut map = HashMap::new();
{state_snapshot_inserts}
        map
    }}

    fn on(&mut self, msg: Self::Msg) {{
        if let Err(err) = self.dispatch_checked(msg) {{
            eprintln!("[a2r-error] {{err}}");
        }}
    }}

    fn view(&self) -> View<Self::Msg> {{
        let base =
{root_view_expr};
        if let Some(err) = &self.last_error {{
            View::col()
                .child(base)
                .child(View::text(format!("ERROR: {{err}}")))
                .build()
        }} else {{
            base
        }}
    }}
}}

fn resolve_script_event(spec: &str) -> Result<Msg, String> {{
    if let Some(label) = spec.strip_prefix("button:") {{
        let (_, msg) = BUTTON_MSGS
            .iter()
            .find(|(l, _)| *l == label)
            .ok_or_else(|| format!("trace-script: unknown button label `{{label}}`"))?;
        return msg_by_name(msg).ok_or_else(|| format!("trace-script: no Msg for `{{msg}}`"));
    }}
    if let Some(key) = spec.strip_prefix("key:") {{
        let (_, msg) = SHORTCUTS
            .iter()
            .find(|(k, _)| *k == key)
            .ok_or_else(|| format!("trace-script: unbound key `{{key}}`"))?;
        return msg_by_name(msg).ok_or_else(|| format!("trace-script: no Msg for `{{msg}}`"));
    }}
    if let Some(msg) = spec.strip_prefix("msg:") {{
        return msg_by_name(msg).ok_or_else(|| format!("trace-script: unknown msg `{{msg}}`"));
    }}
    msg_by_name(spec).ok_or_else(|| format!("trace-script: unknown event spec `{{spec}}`"))
}}

{host_struct_src}

fn run_trace_script(spec_csv: &str) -> Result<(), String> {{
    let mut app = CheckedA2rApp::new()?;
    let init_row = serde_json::json!({{
        "app_id": APP_ID,
        "engine": "a2r",
        "event_idx": 0,
        "msg": "init",
        "handler_symbol": "a2r.init.v1",
        "def_id": "d___age_ev_init",
        "a2r_lib_rs_sha256": A2R_LIB_RS_SHA256,
        "source_sha256": SOURCE_SHA256,
        "a2r_dispatches": app.a2r_dispatches,
        "state": app.state_json(),
        "texts": app.texts,
    }});
    println!("{{}}", init_row);
    for raw in spec_csv.split(',').map(str::trim).filter(|s| !s.is_empty()) {{
        let msg = resolve_script_event(raw)?;
        let row = app.dispatch_checked(msg)?;
        println!("{{}}", row);
    }}
    Ok(())
}}

fn main() -> auto_ui_runtime::ui::AppResult<()> {{
    auto_ui_runtime::linux_package::register_packaged_app(AUTO_LINUX_NATIVE_LIBS);
    auto_ui_runtime::install_ui_host_capabilities();
    let args: Vec<String> = std::env::args().collect();
{env_inits}
    if let Some(pos) = args.iter().position(|a| a == "--trace-script") {{
        let spec = args
            .get(pos + 1)
            .ok_or_else(|| "--trace-script requires a comma-separated event list".to_string())?;
        return run_trace_script(spec).map_err(Into::into);
    }}
    if let Some(val) = args.iter().find_map(|a| a.strip_prefix("--trace-script=")) {{
        return run_trace_script(val).map_err(Into::into);
    }}

    let rc = auto_ui_runtime::ui::desktop_protocol::render_cli::parse_render_cli(&args)
        .map_err(|e| -> Box<dyn std::error::Error> {{ e.into() }})?;
    if let Some((w, h)) = rc.window {{
        std::env::set_var("AUTO_VM_WINDOW", format!("{{}}x{{}}", w, h));
    }}
    if let Some(t) = &rc.title {{
        std::env::set_var("AUTO_VM_TITLE", t);
    }}
    let (base, base_log) = auto_ui_runtime::ui::desktop_protocol::render_cli::resolve_render_base(
        rc.mode,
        std::env::var("AUTO_VM_RENDER").ok().as_deref(),
        None,
    );
    if let Some(l) = &base_log {{
        eprintln!("{{l}}");
    }}

    match base {{
        auto_ui_runtime::ui::desktop_protocol::render_cli::RenderBase::Rq => {{
            let __wrapped = CheckedA2rHost::default();
            #[cfg(not(target_os = "linux"))]
            auto_ui_runtime::ui::desktop_protocol::rqhost::ensure_rqhost_ready()
                .map_err(|e| -> Box<dyn std::error::Error> {{ e.into() }})?;
            let wellknown = auto_ui_runtime::ui::desktop_protocol::rqhost::wellknown_pipe();
            let (w, h) = auto_ui_runtime::ui::desktop_protocol::rqhost::vm_window_size();
            let opts = auto_ui_runtime::ui::desktop_protocol::client_entry::ClientOpts {{
                app_name: APP_ID.to_string(),
                title: std::env::var("AUTO_VM_TITLE").unwrap_or_else(|_| APP_ID.to_string()),
                width: w,
                height: h,
                frame_mode: auto_ui_runtime::ui::desktop_protocol::message::FrameMode::Commands,
                auto_downgraded: false,
                remote: true,
            }};
            auto_ui_runtime::ui::desktop_protocol::client_entry::run_native_client(
                __wrapped,
                opts,
                auto_ui_runtime::ui::desktop_protocol::client_entry::ClientTarget::Rqhost {{
                    wellknown,
                    app_name: APP_ID.to_string(),
                }},
            )
            .map_err(Into::into)
        }}
        auto_ui_runtime::ui::desktop_protocol::render_cli::RenderBase::Desktop => {{
            let Some(endpoint) = rc.desktop_endpoint else {{
                return Err(format!(
                    "desktop mode requires --desktop-endpoint <endpoint> (wellknown: {{}})",
                    auto_ui_runtime::ui::desktop_protocol::rqhost::wellknown_pipe()
                )
                .into());
            }};
            let __wrapped = CheckedA2rHost::default();
            let (w, h) = auto_ui_runtime::ui::desktop_protocol::rqhost::vm_window_size();
            let opts = auto_ui_runtime::ui::desktop_protocol::client_entry::ClientOpts {{
                app_name: APP_ID.to_string(),
                title: std::env::var("AUTO_VM_TITLE").unwrap_or_else(|_| APP_ID.to_string()),
                width: w,
                height: h,
                frame_mode: auto_ui_runtime::ui::desktop_protocol::message::FrameMode::Commands,
                auto_downgraded: false,
                remote: true,
            }};
            auto_ui_runtime::ui::desktop_protocol::client_entry::run_native_client(
                __wrapped,
                opts,
                auto_ui_runtime::ui::desktop_protocol::client_entry::ClientTarget::Desktop {{
                    endpoint,
                    app_name: APP_ID.to_string(),
                }},
            )
            .map_err(Into::into)
        }}
        auto_ui_runtime::ui::desktop_protocol::render_cli::RenderBase::Independent => {{
            auto_ui_runtime::ui::iced::run_app_with_title::<CheckedA2rHost>(
                std::env::var("AUTO_VM_TITLE").ok().as_deref(),
            )
        }}
    }}
}}
"#,
        source_sha256 = source_manifest.source_sha256,
    );

    // Emit sibling `a2r_biz` crate verbatim + main package Cargo.toml cleanly in a staging dir
    let biz_dir = out_crate_dir.join("a2r_biz");
    let biz_src_dir = biz_dir.join("src");
    let app_src_dir = out_crate_dir.join("src");
    fs::create_dir_all(&biz_src_dir)
        .map_err(|e| format!("create {}: {e}", biz_src_dir.display()))?;
    fs::create_dir_all(&app_src_dir)
        .map_err(|e| format!("create {}: {e}", app_src_dir.display()))?;

    let biz_cargo = "[package]\nname = \"a2r_biz\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\ncrate-type = [\"rlib\"]\n";
    fs::write(biz_dir.join("Cargo.toml"), biz_cargo)
        .map_err(|e| format!("write a2r_biz/Cargo.toml: {e}"))?;
    fs::write(biz_src_dir.join("lib.rs"), &compiled.lib_rs)
        .map_err(|e| format!("write a2r_biz/src/lib.rs: {e}"))?;

    let runtime_path = workspace_root
        .join("crates")
        .join("auto-ui-runtime")
        .to_string_lossy()
        .replace('\\', "/");
    let patches = rewrite_workspace_patches(workspace_root)?;
    let runtime_dep = match target.runtime_features() {
        [] => format!("auto-ui-runtime = {{ path = {runtime_path:?} }}"),
        feats => format!("auto-ui-runtime = {{ path = {runtime_path:?}, features = {feats:?} }}"),
    };
    let app_cargo = format!(
        "[package]\n\
         name = {bin_name:?}\n\
         version = \"0.1.0\"\n\
         edition = \"2021\"\n\
         \n\
         [workspace]\n\
         \n\
         [[bin]]\n\
         name = {bin_name:?}\n\
         path = \"src/main.rs\"\n\
         \n\
         [dependencies]\n\
         a2r_biz = {{ path = \"a2r_biz\" }}\n\
         {runtime_dep}\n\
         serde_json = \"1.0\"\n\
         \n\
         {patches}"
    );
    fs::write(out_crate_dir.join("Cargo.toml"), app_cargo)
        .map_err(|e| format!("write Cargo.toml: {e}"))?;
    fs::write(app_src_dir.join("main.rs"), main_rs)
        .map_err(|e| format!("write src/main.rs: {e}"))?;
    let lock_src = workspace_root.join("Cargo.lock");
    if lock_src.is_file() {
        let _ = fs::copy(lock_src, out_crate_dir.join("Cargo.lock"));
    }

    fs::write(
        out_crate_dir.join("source-manifest.txt"),
        &source_manifest.text,
    )
    .map_err(|e| format!("write source-manifest.txt: {e}"))?;

    let record = BuildRecord {
        schema: "auto.build-record/1".to_string(),
        app_id: app_id.to_string(),
        engine: PACKAGE_ENGINE_A2R.to_string(),
        arch: target.arch().to_string(),
        abi: target.abi().to_string(),
        services: services.to_vec(),
        source_sha256: source_manifest.source_sha256,
        source_manifest: source_manifest.entries,
        a2r_lib_rs_sha256,
        producer_tool: format!("auto-ui-tools/{}", env!("CARGO_PKG_VERSION")),
        handlers,
        cells,
        text_count: text_symbols.len(),
        shortcuts: compiled.view_plan.shortcuts,
        native_libs: Vec::new(),
    };
    let rec_json =
        serde_json::to_string_pretty(&record).map_err(|e| format!("serialize build-record: {e}"))?;
    fs::write(out_crate_dir.join("build-record.json"), rec_json)
        .map_err(|e| format!("write build-record.json: {e}"))?;

    Ok(record)
}

#[cfg(feature = "ace-vue")]
fn validate_services_list(services: &[String]) -> Result<(), String> {
    let mut seen_services = BTreeSet::new();
    for svc in services {
        if svc.is_empty()
            || !svc
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
        {
            return Err(format!("a2r.emit: invalid service id `{svc}`"));
        }
        if !seen_services.insert(svc.as_str()) {
            return Err(format!("a2r.emit: duplicate service id `{svc}`"));
        }
    }
    Ok(())
}

/// Emit a standalone multi-unit `rust-ui` Linux A2R package crate into
/// `out_crate_dir` without mutating `project_dir/rust-workspace/`.
#[cfg(feature = "ace-vue")]
pub fn emit_rust_ui_linux_crate_for_target(
    project_dir: &Path,
    app_id: &str,
    out_crate_dir: &Path,
    services: &[String],
    workspace_root: &Path,
    target: PackageTarget,
) -> Result<BuildRecord, String> {
    validate_app_id(app_id)?;
    validate_services_list(services)?;

    let source_manifest = collect_canonical_source_manifest(project_dir)?;
    let source = crate::rust_ui::PacSource::legacy();
    let compiled = crate::rust_ui::compile_rust_ui_app(project_dir, &source)
        .map_err(|e| format!("a2r.rust-ui: {e}"))?
        .ok_or_else(|| {
            format!(
                "a2r.rust-ui: no .at widget components under {}",
                project_dir.display()
            )
        })?;

    let app_src_dir = out_crate_dir.join("src");
    fs::create_dir_all(&app_src_dir)
        .map_err(|e| format!("create {}: {e}", app_src_dir.display()))?;
    fs::write(app_src_dir.join("main.rs"), &compiled.main_rs)
        .map_err(|e| format!("write src/main.rs: {e}"))?;

    let bin_name = bin_name_for_app(app_id);
    let norm_path = |p: PathBuf| p.to_string_lossy().replace('\\', "/");
    let runtime_path = norm_path(workspace_root.join("crates").join("auto-ui-runtime"));
    let lang_root = workspace_root
        .parent()
        .map(|p| p.join("auto-lang"))
        .unwrap_or_else(|| workspace_root.join("../auto-lang"));
    let host_runtime_path = norm_path(lang_root.join("crates").join("auto-host-runtime"));
    let a2r_std_path = norm_path(lang_root.join("crates").join("a2r-std"));
    let media_core_path = norm_path(lang_root.join("crates").join("auto-media-core"));

    let runtime_dep = match target.runtime_features() {
        [] => format!("auto-ui-runtime = {{ path = {runtime_path:?} }}"),
        feats => format!("auto-ui-runtime = {{ path = {runtime_path:?}, features = {feats:?} }}"),
    };
    let iced_features = match target.runtime_features() {
        [] => r#"["wgpu", "tiny-skia", "crisp", "web-colors", "thread-pool", "linux-theme-detection", "wayland", "tokio", "image", "svg", "advanced", "canvas", "unconditional-rendering"]"#,
        _ => r#"["wgpu", "tiny-skia", "crisp", "web-colors", "thread-pool", "linux-theme-detection", "wayland", "x11", "tokio", "image", "svg", "advanced", "canvas", "unconditional-rendering"]"#,
    };
    let patches = rewrite_workspace_patches(workspace_root)?;
    let app_cargo = format!(
        "[package]\n\
         name = {bin_name:?}\n\
         version = \"0.1.0\"\n\
         edition = \"2021\"\n\
         \n\
         [workspace]\n\
         \n\
         [[bin]]\n\
         name = {bin_name:?}\n\
         path = \"src/main.rs\"\n\
         \n\
         [dependencies]\n\
         {runtime_dep}\n\
         auto-host-runtime = {{ path = {host_runtime_path:?} }}\n\
         a2r-std = {{ path = {a2r_std_path:?} }}\n\
         auto-media-core = {{ path = {media_core_path:?} }}\n\
         serde_json = {{ version = \"1.0\", features = [\"preserve_order\"] }}\n\
         serde = {{ version = \"1.0\", features = [\"derive\"] }}\n\
         once_cell = \"1\"\n\
         reqwest = {{ version = \"0.12\", features = [\"blocking\", \"json\", \"multipart\", \"cookies\", \"gzip\", \"brotli\"] }}\n\
         tungstenite = {{ version = \"0.30.0\", features = [\"native-tls\"] }}\n\
         lazy_static = \"1\"\n\
         tokio = {{ version = \"1.49\", features = [\"full\"] }}\n\
         iced = {{ version = \"0.14.0\", default-features = false, features = {iced_features} }}\n\
         \n\
         {patches}"
    );
    fs::write(out_crate_dir.join("Cargo.toml"), app_cargo)
        .map_err(|e| format!("write Cargo.toml: {e}"))?;

    // Sidecar injection adds module declarations and Cargo dependencies.
    // External A2R crates live outside `<project>/rust-workspace/<member>`, so
    // rewrite relative `path = "..."` sidecar deps to absolute paths first.
    let sidecar = resolve_sidecar_relative_paths(&source.sidecar_spec(project_dir), project_dir);
    if !sidecar.is_empty() {
        auto_api_gen::sidecar::apply_sidecar_to_crate(&sidecar, project_dir, out_crate_dir)
            .map_err(|e| format!("a2r.rust-ui: apply sidecar: {e}"))?;
    }

    let lock_src = workspace_root.join("Cargo.lock");
    if lock_src.is_file() {
        let _ = fs::copy(lock_src, out_crate_dir.join("Cargo.lock"));
    }
    fs::write(
        out_crate_dir.join("source-manifest.txt"),
        &source_manifest.text,
    )
    .map_err(|e| format!("write source-manifest.txt: {e}"))?;

    let main_rs_sha256 = sha256_file(&app_src_dir.join("main.rs"))?;
    let record = BuildRecord {
        schema: "auto.build-record/1".to_string(),
        app_id: app_id.to_string(),
        engine: PACKAGE_ENGINE_A2R.to_string(),
        arch: target.arch().to_string(),
        abi: target.abi().to_string(),
        services: services.to_vec(),
        source_sha256: source_manifest.source_sha256,
        source_manifest: source_manifest.entries,
        a2r_lib_rs_sha256: main_rs_sha256,
        producer_tool: format!("auto-ui-tools/{} (rust-ui)", env!("CARGO_PKG_VERSION")),
        handlers: Vec::new(),
        cells: Vec::new(),
        text_count: 0,
        shortcuts: Vec::new(),
        native_libs: Vec::new(),
    };
    let rec_json =
        serde_json::to_string_pretty(&record).map_err(|e| format!("serialize build-record: {e}"))?;
    fs::write(out_crate_dir.join("build-record.json"), rec_json)
        .map_err(|e| format!("write build-record.json: {e}"))?;
    Ok(record)
}

#[cfg(feature = "ace-vue")]
fn should_auto_fallback_to_rust_ui(err: &str) -> bool {
    err.contains("source.age.component-unsupported")
        || err.contains("source.unsupported")
        || err.contains("source.age.component-package-unresolved")
        || (err.contains("a2r.emit: button ") && err.contains("references missing ACE handler"))
}

pub fn emit_a2r_linux_crate_with_emitter(
    project_dir: &Path,
    app_id: &str,
    out_crate_dir: &Path,
    services: &[String],
    workspace_root: &Path,
    target: PackageTarget,
    emitter: LinuxAppEmitter,
) -> Result<(BuildRecord, LinuxAppEmitter), String> {
    emit_a2r_linux_crate_with_emitter_and_libs(
        project_dir,
        app_id,
        out_crate_dir,
        services,
        workspace_root,
        target,
        emitter,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
pub fn emit_a2r_linux_crate_with_emitter_and_libs(
    project_dir: &Path,
    app_id: &str,
    out_crate_dir: &Path,
    services: &[String],
    workspace_root: &Path,
    target: PackageTarget,
    emitter: LinuxAppEmitter,
    native_libs: &[NativeLibEntry],
) -> Result<(BuildRecord, LinuxAppEmitter), String> {
    let (mut record, used_emitter) = match emitter {
        LinuxAppEmitter::CheckedA2r => emit_checked_a2r_linux_crate_for_target(
            project_dir,
            app_id,
            out_crate_dir,
            services,
            workspace_root,
            target,
        )
        .map(|r| (r, LinuxAppEmitter::CheckedA2r)),
        LinuxAppEmitter::RustUi => emit_rust_ui_linux_crate_for_target(
            project_dir,
            app_id,
            out_crate_dir,
            services,
            workspace_root,
            target,
        )
        .map(|r| (r, LinuxAppEmitter::RustUi)),
        LinuxAppEmitter::Auto => match emit_checked_a2r_linux_crate_for_target(
            project_dir,
            app_id,
            out_crate_dir,
            services,
            workspace_root,
            target,
        ) {
            Ok(r) => Ok((r, LinuxAppEmitter::CheckedA2r)),
            Err(err) if should_auto_fallback_to_rust_ui(&err) => {
                if out_crate_dir.exists() {
                    let _ = fs::remove_dir_all(out_crate_dir);
                }
                emit_rust_ui_linux_crate_for_target(
                    project_dir,
                    app_id,
                    out_crate_dir,
                    services,
                    workspace_root,
                    target,
                )
                .map(|r| (r, LinuxAppEmitter::RustUi))
            }
            Err(err) => Err(err),
        },
    }?;
    // Always register packaged mode and any compile-time pinned native sidecar
    // digests at startup of emitted Linux A2R crates (both checked-a2r and rust-ui).
    let main_rs = out_crate_dir.join("src").join("main.rs");
    if main_rs.is_file() {
        let mut src = fs::read_to_string(&main_rs)
            .map_err(|e| format!("read {}: {e}", main_rs.display()))?;
        let mut entries = String::new();
        for lib in native_libs {
            entries.push_str(&format!("    ({:?}, {:?}),\n", lib.path, lib.sha256));
        }
        src.push_str(&format!(
            "\n/// PLAN-1445 compile-time pinned native sidecar digests (independent of on-disk manifest).\n\
             const AUTO_LINUX_NATIVE_LIBS: &[(&str, &str)] = &[\n{entries}];\n"
        ));
        if !src.contains("register_packaged_app(AUTO_LINUX_NATIVE_LIBS)") {
            let needle = "fn main()";
            if let Some(fn_pos) = src.find(needle) {
                if let Some(brace_rel) = src[fn_pos..].find('{') {
                    let insert_at = fn_pos + brace_rel + 1;
                    src.insert_str(
                        insert_at,
                        "\n    auto_ui_runtime::linux_package::register_packaged_app(AUTO_LINUX_NATIVE_LIBS);",
                    );
                }
            }
        }
        fs::write(&main_rs, src)
            .map_err(|e| format!("write {}: {e}", main_rs.display()))?;
        record.a2r_lib_rs_sha256 = sha256_file(&main_rs)?;
    }
    record.native_libs = native_libs.to_vec();
    let rec_json = serde_json::to_string_pretty(&record)
        .map_err(|e| format!("serialize build-record: {e}"))?;
    fs::write(out_crate_dir.join("build-record.json"), rec_json)
        .map_err(|e| format!("write build-record.json: {e}"))?;
    Ok((record, used_emitter))
}

fn normalize_lexical_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp);
                }
            }
            _ => out.push(comp),
        }
    }
    out
}

fn format_cargo_abs_path(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let s = resolved.to_string_lossy().replace('\\', "/");
    s.strip_prefix("//?/").unwrap_or(&s).to_string()
}

fn rewrite_inline_toml_path(value: &str, project_dir: &Path) -> String {
    let trimmed = value.trim();
    if !trimmed.starts_with('{') {
        return value.to_string();
    }
    let Some(key_idx) = trimmed.find("path") else {
        return value.to_string();
    };
    let after_key = &trimmed[key_idx + 4..];
    let after_ws = after_key.trim_start();
    let Some(after_eq) = after_ws.strip_prefix('=') else {
        return value.to_string();
    };
    let after_eq_ws = after_eq.trim_start();
    let quote = after_eq_ws.chars().next();
    if quote != Some('"') && quote != Some('\'') {
        return value.to_string();
    }
    let q = quote.unwrap();
    let inner = &after_eq_ws[q.len_utf8()..];
    let Some(end_q) = inner.find(q) else {
        return value.to_string();
    };
    let raw_rel = &inner[..end_q];
    if Path::new(raw_rel).is_absolute() {
        return value.to_string();
    }
    // `pac.at` rust_sidecar path deps are authored relative to
    // `<project>/rust-workspace/<member>`, falling back to `<project>`.
    let candidates = [
        normalize_lexical_path(&project_dir.join("rust-workspace").join("_").join(raw_rel)),
        normalize_lexical_path(&project_dir.join(raw_rel)),
    ];
    let Some(found) = candidates.iter().find(|p| p.is_dir()) else {
        return value.to_string();
    };
    let abs = format_cargo_abs_path(found);
    let prefix_len = trimmed.len() - after_eq_ws.len();
    let rest = &inner[end_q + q.len_utf8()..];
    format!("{}\"{}\"{}", &trimmed[..prefix_len], abs, rest)
}

fn resolve_sidecar_relative_paths(
    spec: &auto_api_gen::sidecar::SidecarSpec,
    project_dir: &Path,
) -> auto_api_gen::sidecar::SidecarSpec {
    auto_api_gen::sidecar::SidecarSpec {
        modules: spec.modules.clone(),
        deps: spec
            .deps
            .iter()
            .map(|(name, ver)| (name.clone(), rewrite_inline_toml_path(ver, project_dir)))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        collect_front_at_files, parse_and_hash_native_lib, resolve_sidecar_relative_paths,
        should_auto_fallback_to_rust_ui, stage_package_dir_for_target,
        stage_package_dir_for_target_with_libs, verify_package_dir_for_target, BuildRecord,
        PackageTarget, PACKAGE_ENGINE_A2R,
    };
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn collect_front_at_files_skips_package_manifests() {
        let dir = std::env::temp_dir().join(format!(
            "plan282-front-at-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("app.at"), "widget App {}\n").unwrap();
        fs::write(dir.join("package.at"), "package demo {}\n").unwrap();
        fs::write(dir.join("pac.at"), "package demo {}\n").unwrap();
        fs::write(dir.join("sub/helper.at"), "widget Helper {}\n").unwrap();
        fs::write(dir.join("sub/package.at"), "package sub {}\n").unwrap();
        fs::write(dir.join("notes.txt"), "ignored\n").unwrap();

        let files = collect_front_at_files(&dir).expect("collect front .at files");
        let names: Vec<String> = files
            .iter()
            .map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"))
            .collect();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(names, vec!["app.at", "sub/helper.at"]);
    }

    #[test]
    fn auto_fallback_matches_expected_checked_a2r_diagnostics() {
        assert!(should_auto_fallback_to_rust_ui(
            "source.age.component-package-unresolved: missing project component package official"
        ));
        assert!(should_auto_fallback_to_rust_ui(
            "a2r.emit: button `Save` references missing ACE handler `Save`"
        ));
        assert!(should_auto_fallback_to_rust_ui(
            "source.age.component-unsupported: custom widget"
        ));
        assert!(should_auto_fallback_to_rust_ui(
            "source.unsupported: feature"
        ));
        assert!(!should_auto_fallback_to_rust_ui(
            "a2r.emit: unrelated syntax error"
        ));
        assert!(!should_auto_fallback_to_rust_ui(
            "a2r.emit: button `Save` has invalid label"
        ));
    }

    #[test]
    fn resolve_sidecar_relative_paths_rewrites_workspace_relative_dep() {
        let base = std::env::temp_dir().join(format!(
            "a2r-sidecar-path-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let project = base.join("app");
        let crate_dir = base.join("crates").join("demo");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&crate_dir).unwrap();

        let spec = auto_api_gen::sidecar::SidecarSpec {
            modules: vec![("term".to_string(), PathBuf::from("term.rs"))],
            deps: vec![
                ("libloading".to_string(), "0.8".to_string()),
                (
                    "demo".to_string(),
                    "{ path = \"../../../crates/demo\", package = \"demo\" }".to_string(),
                ),
            ],
        };
        let resolved = resolve_sidecar_relative_paths(&spec, &project);
        let _ = fs::remove_dir_all(&base);

        assert_eq!(resolved.deps[0].1, "0.8");
        assert!(
            resolved.deps[1].1.contains("/crates/demo\"") && !resolved.deps[1].1.contains(".."),
            "unexpected resolved dep: {}",
            resolved.deps[1].1
        );
        assert!(resolved.deps[1].1.contains("package = \"demo\""));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn native_lib_binding_stages_verifies_and_rejects_tampering() {
        let base = std::env::temp_dir().join(format!(
            "plan1445-a2r-pkg-lib-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // Build minimal synthetic ELF64 AArch64 PIE executable and ET_DYN shared lib headers.
        let mut fake_exe = vec![0u8; 256];
        fake_exe[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        fake_exe[4] = 2; // ELFCLASS64
        fake_exe[5] = 1; // ELFDATA2LSB
        fake_exe[6] = 1; // EV_CURRENT
        fake_exe[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN
        fake_exe[18..20].copy_from_slice(&0x00b7u16.to_le_bytes()); // EM_AARCH64
        fake_exe[24..32].copy_from_slice(&0x1000u64.to_le_bytes()); // e_entry != 0
        fake_exe[32..40].copy_from_slice(&64u64.to_le_bytes()); // e_phoff = 64
        fake_exe[54..56].copy_from_slice(&56u16.to_le_bytes()); // e_phentsize = 56
        fake_exe[56..58].copy_from_slice(&2u16.to_le_bytes()); // e_phnum = 2
        // phdr 0: PT_LOAD (1)
        fake_exe[64..68].copy_from_slice(&1u32.to_le_bytes());
        // phdr 1: PT_INTERP (3)
        fake_exe[120..124].copy_from_slice(&3u32.to_le_bytes());

        let mut fake_so = vec![0u8; 128];
        fake_so[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        fake_so[4] = 2;
        fake_so[5] = 1;
        fake_so[6] = 1;
        fake_so[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN
        fake_so[18..20].copy_from_slice(&0x00b7u16.to_le_bytes()); // EM_AARCH64
        fake_so[120..127].copy_from_slice(b"lib-v01");

        let mut old_so = fake_so.clone();
        old_so[120..127].copy_from_slice(b"lib-v00");

        let mut x64_so = fake_so.clone();
        x64_so[18..20].copy_from_slice(&0x003eu16.to_le_bytes()); // EM_X86_64

        let exe_path = base.join("autonix-term");
        let so_path = base.join("libautoterm_core.so");
        let old_so_path = base.join("old.so");
        let x64_so_path = base.join("x64.so");
        fs::write(&exe_path, &fake_exe).unwrap();
        fs::write(&so_path, &fake_so).unwrap();
        fs::write(&old_so_path, &old_so).unwrap();
        fs::write(&x64_so_path, &x64_so).unwrap();

        let (lib_entry, lib_src) = parse_and_hash_native_lib(
            &format!("lib/libautoterm_core.so={}", so_path.display()),
            PackageTarget::SparkArm64Dev,
        )
        .unwrap();
        // Wrong-arch shared library must be rejected.
        assert!(parse_and_hash_native_lib(
            &format!("lib/libautoterm_core.so={}", x64_so_path.display()),
            PackageTarget::SparkArm64Dev,
        )
        .is_err());

        let record = BuildRecord {
            schema: "auto.build-record/1".to_string(),
            app_id: "term".to_string(),
            engine: PACKAGE_ENGINE_A2R.to_string(),
            arch: PackageTarget::SparkArm64Dev.arch().to_string(),
            abi: PackageTarget::SparkArm64Dev.abi().to_string(),
            services: Vec::new(),
            source_sha256: "a".repeat(64),
            source_manifest: Vec::new(),
            a2r_lib_rs_sha256: "b".repeat(64),
            producer_tool: "test".to_string(),
            handlers: Vec::new(),
            cells: Vec::new(),
            text_count: 0,
            shortcuts: Vec::new(),
            native_libs: vec![lib_entry.clone()],
        };

        let staging = base.join("staging");
        let (manifest, release) = stage_package_dir_for_target_with_libs(
            &staging,
            "term",
            &exe_path,
            &record,
            PackageTarget::SparkArm64Dev,
            &[(lib_entry.clone(), lib_src)],
        )
        .unwrap();
        assert_eq!(manifest.native_libs, vec![lib_entry.clone()]);
        assert_eq!(release.native_libs, vec![lib_entry]);

        // Good package verifies.
        verify_package_dir_for_target(&staging, Some(&release), PackageTarget::SparkArm64Dev)
            .unwrap();

        // Replace with valid same-arch old library -> verify MUST reject.
        let installed_so = staging.join("lib/libautoterm_core.so");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(&installed_so, fs::Permissions::from_mode(0o644));
        }
        fs::write(&installed_so, &old_so).unwrap();
        let err = verify_package_dir_for_target(&staging, Some(&release), PackageTarget::SparkArm64Dev)
            .unwrap_err();
        assert!(err.contains("sha256 mismatch"), "{err}");

        // Delete library -> verify MUST reject.
        fs::remove_file(&installed_so).unwrap();
        let err = verify_package_dir_for_target(&staging, Some(&release), PackageTarget::SparkArm64Dev)
            .unwrap_err();
        assert!(err.contains("missing native_lib"), "{err}");

        // Restore library -> verify passes again.
        fs::write(&installed_so, &fake_so).unwrap();
        verify_package_dir_for_target(&staging, Some(&release), PackageTarget::SparkArm64Dev)
            .unwrap();

        // Non-sidecar package compatibility: empty native_libs still verifies cleanly.
        let plain_staging = base.join("plain");
        let mut plain_rec = record;
        plain_rec.native_libs.clear();
        let (pm, pr) = stage_package_dir_for_target(
            &plain_staging,
            "term",
            &exe_path,
            &plain_rec,
            PackageTarget::SparkArm64Dev,
        )
        .unwrap();
        assert!(pm.native_libs.is_empty());
        verify_package_dir_for_target(&plain_staging, Some(&pr), PackageTarget::SparkArm64Dev)
            .unwrap();

        let _ = fs::remove_dir_all(&base);
    }
}
