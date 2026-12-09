//! Desktop shell pack path resolution (VM-free filesystem discovery).

/// Host-explicit shell pack directory override (`DesktopOptions.shell_pack`;
/// highest precedence over env and sibling/main checkout probes).
static SHELL_PACK_OVERRIDE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Install the explicit host shell pack directory override (first caller wins).
pub fn set_shell_pack_override(dir: std::path::PathBuf) {
    let _ = SHELL_PACK_OVERRIDE.set(dir);
}

/// Resolve shell pack directory in precedence order:
/// 1. Explicit `set_shell_pack_override`
/// 2. `AUTO_SHELL_PACK` env (authoritative when set: non-dir disables fallback)
/// 3. Sibling `../auto-os/shell` in the same worktree/repo group
/// 4. Main checkout fallback `D:/autostack/auto-os/shell`
pub fn resolve_shell_pack_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Some(dir) = SHELL_PACK_OVERRIDE.get() {
        return Some(dir.clone());
    }
    if let Some(env) = std::env::var_os("AUTO_SHELL_PACK") {
        let p = PathBuf::from(env);
        return p.is_dir().then_some(p);
    }
    let group_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .map(|p| p.to_path_buf());
    [
        group_dir.map(|p| p.join("auto-os").join("shell")),
        Some(PathBuf::from("D:/autostack/auto-os/shell")),
    ]
    .into_iter()
    .flatten()
    .find(|d| d.is_dir())
}
