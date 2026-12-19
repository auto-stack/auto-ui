//! Cross-prepare the prebuilt `ui980` native FFI provider (`libf0_text_provider.so` +
//! `libf0_text_provider.a` + `f0-build-stamp.txt`) for a target triple without running `rustc`
//! on the target device (PLAN-250 T-02).

use std::path::PathBuf;
use std::process::Command;

use auto_ui_runtime::ui::ace_node_desktop::UI980_PROVIDER_SOURCE;

fn next_arg(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn main() -> Result<(), String> {
    let mut target: Option<String> = None;
    let mut out_root: Option<PathBuf> = None;
    let mut rustc_identity: Option<String> = None;
    let mut linker: Option<PathBuf> = None;
    let mut strip_debuginfo = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--target" => target = Some(next_arg(&mut args, "--target")?),
            "--out-root" => out_root = Some(PathBuf::from(next_arg(&mut args, "--out-root")?)),
            "--rustc-identity" => rustc_identity = Some(next_arg(&mut args, "--rustc-identity")?),
            "--linker" => linker = Some(PathBuf::from(next_arg(&mut args, "--linker")?)),
            "--strip-debuginfo" => strip_debuginfo = true,
            other => return Err(format!("unknown argument `{other}`")),
        }
    }

    let target = target.ok_or("missing --target")?;
    let out_root = out_root.ok_or("missing --out-root")?;
    let rustc_identity = rustc_identity.unwrap_or_else(|| {
        let out = Command::new("rustc")
            .arg("--version")
            .output()
            .expect("rustc --version");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    });

    let target_source = UI980_PROVIDER_SOURCE.replacen(
        "target=x86_64-pc-windows-msvc",
        &format!("target={target}"),
        1,
    );

    let host_source = UI980_PROVIDER_SOURCE.replacen(
        "target=x86_64-pc-windows-msvc",
        &format!("target={}", ace_abi::rust_provider::host_rust_target()),
        1,
    );

    // `generate_shim` only depends on exported signatures, not host triple.
    let described = ace_abi::rust_provider::describe_rust_provider(
        &host_source,
        rustc_identity.clone(),
        out_root.join("dummy.dll"),
        out_root.join("dummy.lib"),
    )?;
    let provider_digest = ace_foreign_contract::blake3_hex(target_source.as_bytes());
    let shim_digest = ace_foreign_contract::blake3_hex(described.shim_source.as_bytes());
    let stamp = format!("{provider_digest}\n{shim_digest}\n{rustc_identity}\n");

    let crate_dir = out_root.join("f0-provider-crate");
    let src_dir = crate_dir.join("src");
    let out_dir = out_root.join("out");
    std::fs::create_dir_all(&src_dir).map_err(|e| format!("create src dir: {e}"))?;
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("create out dir: {e}"))?;

    std::fs::write(src_dir.join("provider.rs"), &target_source)
        .map_err(|e| format!("write provider.rs: {e}"))?;
    std::fs::write(src_dir.join("shim.rs"), &described.shim_source)
        .map_err(|e| format!("write shim.rs: {e}"))?;
    std::fs::write(
        src_dir.join("lib.rs"),
        format!(
            "{target_source}\n// PLAN-967 F0 build unit: provider + generated shim, one closure.\n{}",
            described.shim_source
        ),
    )
    .map_err(|e| format!("write lib.rs: {e}"))?;

    let out_dir_str = out_dir.to_str().ok_or("non-utf8 out dir")?.to_string();
    let rustc = std::env::var("AC741_RUSTC").unwrap_or_else(|_| "rustc".into());

    let mut cdylib_cmd = Command::new(&rustc);
    cdylib_cmd
        .args([
            "--target",
            target.as_str(),
            "--edition",
            "2021",
            "--crate-type",
            "cdylib",
            "--crate-name",
            "f0_text_provider",
            "--cap-lints",
            "allow",
            "src/lib.rs",
            "--out-dir",
            &out_dir_str,
        ])
        .current_dir(&crate_dir);
    if strip_debuginfo || target.contains("linux") {
        cdylib_cmd.args(["-C", "strip=debuginfo"]);
    }
    if let Some(ref link) = linker {
        cdylib_cmd
            .arg("-C")
            .arg(format!("linker={}", link.display()))
            .args(["-C", "linker-flavor=gcc"]);
    }
    let cdylib_out = cdylib_cmd
        .output()
        .map_err(|e| format!("spawn rustc cdylib: {e}"))?;
    if !cdylib_out.status.success() {
        return Err(format!(
            "rustc cdylib build failed ({target}): {}",
            String::from_utf8_lossy(&cdylib_out.stderr)
        ));
    }

    let staticlib_out = Command::new(&rustc)
        .args([
            "--target",
            target.as_str(),
            "--edition",
            "2021",
            "--crate-type",
            "staticlib",
            "--crate-name",
            "f0_text_provider",
            "--cap-lints",
            "allow",
            "src/lib.rs",
            "--out-dir",
            &out_dir_str,
        ])
        .current_dir(&crate_dir)
        .output()
        .map_err(|e| format!("spawn rustc staticlib: {e}"))?;
    if !staticlib_out.status.success() {
        return Err(format!(
            "rustc staticlib build failed ({target}): {}",
            String::from_utf8_lossy(&staticlib_out.stderr)
        ));
    }

    std::fs::write(out_dir.join("f0-build-stamp.txt"), &stamp)
        .map_err(|e| format!("write f0-build-stamp.txt: {e}"))?;

    let (cdylib_name, staticlib_name) = if target.contains("linux") {
        ("libf0_text_provider.so", "libf0_text_provider.a")
    } else {
        ("f0_text_provider.dll", "f0_text_provider.lib")
    };
    let cdylib_path = out_dir.join(cdylib_name);
    let staticlib_path = out_dir.join(staticlib_name);
    if !cdylib_path.is_file() || !staticlib_path.is_file() {
        return Err(format!(
            "prepared ui980 artifacts incomplete in {}",
            out_dir.display()
        ));
    }

    let report = serde_json::json!({
        "target": target,
        "out_root": out_root,
        "out_dir": out_dir,
        "cdylib": cdylib_path,
        "staticlib": staticlib_path,
        "provider_digest": provider_digest,
        "shim_digest": shim_digest,
        "rustc_identity": rustc_identity,
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(())
}
