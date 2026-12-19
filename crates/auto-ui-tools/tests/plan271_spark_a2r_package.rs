//! PLAN-271 (M3.5 S2c): Spark ARM64 A2R dev package target isolation, ELF64 PIE
//! validation, cross-target refusal, atomic release rollback, and launch-dev checks.

use auto_ui_tools::a2r_linux_pkg::{
    emit_checked_a2r_linux_crate_for_target, finalize_package_atomic_for_target,
    sha256_file, stage_package_dir_for_target, verify_package_dir,
    verify_package_dir_for_target, PackageTarget, ReleaseIdentity, LINUX_AARCH64_ARCH,
    LINUX_AARCH64_DEV_ABI, LINUX_X86_64_ABI, LINUX_X86_64_ARCH,
    SPARK_DEV_RELEASE_SIGNATURE_STATUS,
};
use std::fs;
use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .expect("workspace root")
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap().flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_all(&p, &target);
        } else {
            fs::copy(&p, &target).unwrap();
        }
    }
}

fn synthetic_elf64(e_machine: u16, e_type: u16, ph_types: &[u32], tag: u8) -> Vec<u8> {
    let ehdr_len = 64usize;
    let phent_len = 56usize;
    let total = ehdr_len + ph_types.len() * phent_len + 64;
    let mut b = vec![tag; total];
    b[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
    b[4] = 2; // ELFCLASS64
    b[5] = 1; // ELFDATA2LSB
    b[6] = 1; // EV_CURRENT
    b[7] = 0; // ELFOSABI_NONE
    b[16..18].copy_from_slice(&e_type.to_le_bytes());
    b[18..20].copy_from_slice(&e_machine.to_le_bytes());
    b[20..24].copy_from_slice(&1u32.to_le_bytes()); // e_version
    b[24..32].copy_from_slice(&0x1000u64.to_le_bytes()); // e_entry
    b[32..40].copy_from_slice(&(ehdr_len as u64).to_le_bytes()); // e_phoff
    b[52..54].copy_from_slice(&(ehdr_len as u16).to_le_bytes()); // e_ehsize
    b[54..56].copy_from_slice(&(phent_len as u16).to_le_bytes()); // e_phentsize
    b[56..58].copy_from_slice(&(ph_types.len() as u16).to_le_bytes()); // e_phnum
    for (idx, p_type) in ph_types.iter().enumerate() {
        let off = ehdr_len + idx * phent_len;
        b[off..off + 4].copy_from_slice(&p_type.to_le_bytes());
    }
    b
}

#[test]
fn v01_target_isolation_between_spark_arm64_dev_and_aunix_x86_64() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let counter = ws.join("examples/ui/002-counter");

    let out_x86 = tmp.path().join("crate-x86");
    let rec_x86 = emit_checked_a2r_linux_crate_for_target(
        &counter,
        "counter",
        &out_x86,
        &[],
        &ws,
        PackageTarget::AunixX86_64,
    )
    .unwrap();

    let out_arm = tmp.path().join("crate-arm");
    let rec_arm = emit_checked_a2r_linux_crate_for_target(
        &counter,
        "counter",
        &out_arm,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
    )
    .unwrap();

    // Shared checked business source and verbatim a2r_biz output.
    assert_eq!(rec_x86.source_sha256, rec_arm.source_sha256);
    assert_eq!(rec_x86.a2r_lib_rs_sha256, rec_arm.a2r_lib_rs_sha256);
    assert!(rec_arm
        .shortcuts
        .iter()
        .any(|(k, m)| k == "ArrowUp" && m == "Inc"));

    // Distinct target identities.
    assert_eq!(rec_x86.arch, LINUX_X86_64_ARCH);
    assert_eq!(rec_x86.abi, LINUX_X86_64_ABI);
    assert_eq!(rec_arm.arch, LINUX_AARCH64_ARCH);
    assert_eq!(rec_arm.abi, LINUX_AARCH64_DEV_ABI);

    // Distinct runtime features in generated Cargo.toml (pure Wayland vs opt-in linux-x11).
    let toml_x86 = fs::read_to_string(out_x86.join("Cargo.toml")).unwrap();
    let toml_arm = fs::read_to_string(out_arm.join("Cargo.toml")).unwrap();
    assert!(
        !toml_x86.contains("linux-x11"),
        "default x86 crate must stay pure Wayland: {toml_x86}"
    );
    assert!(
        toml_arm.contains("features = [\"linux-x11\"]"),
        "spark-arm64-dev crate must opt into linux-x11: {toml_arm}"
    );

    // Generated main.rs avoids recursive rqhost spawn on Linux.
    let main_arm = fs::read_to_string(out_arm.join("src/main.rs")).unwrap();
    assert!(
        main_arm.contains("#[cfg(not(target_os = \"linux\"))]"),
        "Linux RQ branch must not call ensure_rqhost_ready()"
    );
}

#[test]
fn v02_elf_aarch64_accepts_pie_with_pt_interp_and_rejects_shared_lib_and_x86_64() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let counter = ws.join("examples/ui/002-counter");
    let out_arm = tmp.path().join("crate-arm");
    let rec_arm = emit_checked_a2r_linux_crate_for_target(
        &counter,
        "counter",
        &out_arm,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
    )
    .unwrap();

    // Valid ARM64 PIE (ET_DYN + PT_LOAD + PT_INTERP).
    let pie = tmp.path().join("arm64-pie");
    fs::write(&pie, synthetic_elf64(0x00b7, 3, &[1, 3], 1)).unwrap();
    let (manifest, release) = stage_package_dir_for_target(
        &tmp.path().join("stage-pie"),
        "counter",
        &pie,
        &rec_arm,
        PackageTarget::SparkArm64Dev,
    )
    .expect("valid AArch64 PIE must pass");
    assert_eq!(manifest.arch, LINUX_AARCH64_ARCH);
    assert_eq!(manifest.abi, LINUX_AARCH64_DEV_ABI);
    assert_eq!(release.signature_status, SPARK_DEV_RELEASE_SIGNATURE_STATUS);

    // AArch64 shared library (ET_DYN + PT_LOAD, NO PT_INTERP) must be rejected.
    let so = tmp.path().join("arm64-so");
    fs::write(&so, synthetic_elf64(0x00b7, 3, &[1], 2)).unwrap();
    let err_so = stage_package_dir_for_target(
        &tmp.path().join("stage-so"),
        "counter",
        &so,
        &rec_arm,
        PackageTarget::SparkArm64Dev,
    )
    .err()
    .expect("shared library without PT_INTERP must be rejected");
    assert!(
        err_so.contains("PT_INTERP") || err_so.contains("shared library"),
        "err_so={err_so}"
    );

    // x86-64 executable (EM_X86_64) must be rejected under spark-arm64-dev.
    let x86 = tmp.path().join("x86-pie");
    fs::write(&x86, synthetic_elf64(0x003e, 3, &[1, 3], 3)).unwrap();
    let err_x86 = stage_package_dir_for_target(
        &tmp.path().join("stage-x86"),
        "counter",
        &x86,
        &rec_arm,
        PackageTarget::SparkArm64Dev,
    )
    .err()
    .expect("x86-64 ELF must be rejected for spark-arm64-dev");
    assert!(err_x86.contains("EM_AARCH64"), "err_x86={err_x86}");
}

#[test]
fn v04_v06_cross_target_and_self_consistent_wrong_arch_refused_with_zero_spawn() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let counter = ws.join("examples/ui/002-counter");

    let out_arm = tmp.path().join("crate-arm");
    let rec_arm = emit_checked_a2r_linux_crate_for_target(
        &counter,
        "counter",
        &out_arm,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
    )
    .unwrap();
    let out_x86 = tmp.path().join("crate-x86");
    let rec_x86 = emit_checked_a2r_linux_crate_for_target(
        &counter,
        "counter",
        &out_x86,
        &[],
        &ws,
        PackageTarget::AunixX86_64,
    )
    .unwrap();

    let arm_pie = tmp.path().join("arm64-pie");
    fs::write(&arm_pie, synthetic_elf64(0x00b7, 3, &[1, 3], 11)).unwrap();
    let x86_pie = tmp.path().join("x86-pie");
    fs::write(&x86_pie, synthetic_elf64(0x003e, 3, &[1, 3], 22)).unwrap();

    let arm_pkg = tmp.path().join("pkg-arm");
    let (_, arm_rel) = stage_package_dir_for_target(
        &arm_pkg,
        "counter",
        &arm_pie,
        &rec_arm,
        PackageTarget::SparkArm64Dev,
    )
    .unwrap();

    let x86_pkg = tmp.path().join("pkg-x86");
    let (_, x86_rel) = stage_package_dir_for_target(
        &x86_pkg,
        "counter",
        &x86_pie,
        &rec_x86,
        PackageTarget::AunixX86_64,
    )
    .unwrap();

    // V-06: default Aunix x86-64 verifier refuses Spark ARM64 dev package!
    let err_default = verify_package_dir(&arm_pkg, Some(&arm_rel))
        .err()
        .expect("default x86 verifier must refuse ARM64 dev package");
    assert!(err_default.contains("unsupported arch"), "err={err_default}");

    // Cross-target: Spark ARM64 verifier refuses x86-64 package!
    let err_arm_on_x86 =
        verify_package_dir_for_target(&x86_pkg, Some(&x86_rel), PackageTarget::SparkArm64Dev)
            .err()
            .expect("spark-arm64-dev verifier must refuse x86-64 package");
    assert!(err_arm_on_x86.contains("unsupported arch"), "err={err_arm_on_x86}");

    // Self-consistent wrong-arch copy: replace ELF with x86-64 and recompute manifest + release digests.
    let bad_copy = tmp.path().join("pkg-self-consistent-x86");
    copy_dir_all(&arm_pkg, &bad_copy);
    let bad_elf = bad_copy.join("bin/autonix-counter");
    fs::copy(&x86_pie, &bad_elf).unwrap();
    let bad_elf_sha = sha256_file(&bad_elf).unwrap();
    let mpath = bad_copy.join("package-manifest.json");
    let mut mjson: serde_json::Value =
        serde_json::from_slice(&fs::read(&mpath).unwrap()).unwrap();
    mjson["elf_sha256"] = serde_json::json!(bad_elf_sha);
    let mbytes = serde_json::to_vec_pretty(&mjson).unwrap();
    fs::write(&mpath, &mbytes).unwrap();
    let mut bad_rel: ReleaseIdentity = arm_rel.clone();
    bad_rel.elf_sha256 = bad_elf_sha;
    bad_rel.manifest_sha256 = sha256_file(&mpath).unwrap();

    let err_sc =
        verify_package_dir_for_target(&bad_copy, Some(&bad_rel), PackageTarget::SparkArm64Dev)
            .err()
            .expect("self-consistent wrong-arch copy must still be rejected by ELF machine check");
    assert!(err_sc.contains("EM_AARCH64"), "err_sc={err_sc}");

    // CLI launch-dev refusals (zero spawn).
    let bin = env!("CARGO_BIN_EXE_emit-aunix-a2r-app");
    let arm_rel_path = tmp.path().join("arm.release.json");
    fs::write(&arm_rel_path, serde_json::to_vec_pretty(&arm_rel).unwrap()).unwrap();
    let bad_rel_path = tmp.path().join("bad.release.json");
    fs::write(&bad_rel_path, serde_json::to_vec_pretty(&bad_rel).unwrap()).unwrap();

    // Missing release
    let st_missing = std::process::Command::new(bin)
        .args([
            "launch-dev",
            "--package-target",
            "spark-arm64-dev",
            "--pkg",
            arm_pkg.to_str().unwrap(),
            "--render-mode",
            "independent",
        ])
        .output()
        .unwrap();
    assert!(!st_missing.status.success());

    // Unknown render mode
    let st_mode = std::process::Command::new(bin)
        .args([
            "launch-dev",
            "--package-target",
            "spark-arm64-dev",
            "--pkg",
            arm_pkg.to_str().unwrap(),
            "--release",
            arm_rel_path.to_str().unwrap(),
            "--render-mode",
            "bogus",
        ])
        .output()
        .unwrap();
    assert!(!st_mode.status.success());

    // Wrong target on launch-dev
    let st_tgt = std::process::Command::new(bin)
        .args([
            "launch-dev",
            "--package-target",
            "aunix-x86_64",
            "--pkg",
            arm_pkg.to_str().unwrap(),
            "--release",
            arm_rel_path.to_str().unwrap(),
            "--render-mode",
            "independent",
        ])
        .output()
        .unwrap();
    assert!(!st_tgt.status.success());

    // Self-consistent wrong-arch ELF
    let st_arch = std::process::Command::new(bin)
        .args([
            "launch-dev",
            "--package-target",
            "spark-arm64-dev",
            "--pkg",
            bad_copy.to_str().unwrap(),
            "--release",
            bad_rel_path.to_str().unwrap(),
            "--render-mode",
            "independent",
        ])
        .output()
        .unwrap();
    assert!(!st_arch.status.success());
    assert!(
        String::from_utf8_lossy(&st_arch.stderr).contains("EM_AARCH64"),
        "stderr={}",
        String::from_utf8_lossy(&st_arch.stderr)
    );
}

#[test]
fn v05_atomic_release_failure_preserves_prior_good_package_and_release() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let counter = ws.join("examples/ui/002-counter");
    let out_arm = tmp.path().join("crate-arm");
    let rec_arm = emit_checked_a2r_linux_crate_for_target(
        &counter,
        "counter",
        &out_arm,
        &[],
        &ws,
        PackageTarget::SparkArm64Dev,
    )
    .unwrap();

    let elf_v1 = tmp.path().join("arm64-v1");
    let elf_v2 = tmp.path().join("arm64-v2");
    fs::write(&elf_v1, synthetic_elf64(0x00b7, 3, &[1, 3], 1)).unwrap();
    fs::write(&elf_v2, synthetic_elf64(0x00b7, 3, &[1, 3], 2)).unwrap();

    let target_dir = tmp.path().join("installed/counter");
    let rel_path = tmp.path().join("installed/counter.release.json");

    let (_, rel_v1) = finalize_package_atomic_for_target(
        &tmp.path().join("staging-v1"),
        &target_dir,
        &rel_path,
        "counter",
        &elf_v1,
        &rec_arm,
        None,
        PackageTarget::SparkArm64Dev,
    )
    .unwrap();
    let baseline_manifest = fs::read(target_dir.join("package-manifest.json")).unwrap();
    let baseline_elf = fs::read(target_dir.join("bin/autonix-counter")).unwrap();
    let baseline_rel = fs::read(&rel_path).unwrap();

    for mode in ["verify", "promote", "release"] {
        let err = finalize_package_atomic_for_target(
            &tmp.path().join(format!("staging-fail-{mode}")),
            &target_dir,
            &rel_path,
            "counter",
            &elf_v2,
            &rec_arm,
            Some(mode),
            PackageTarget::SparkArm64Dev,
        )
        .err()
        .unwrap_or_else(|| panic!("inject_fail={mode} must fail"));
        assert!(err.contains(mode), "err={err}");
        assert_eq!(
            fs::read(target_dir.join("package-manifest.json")).unwrap(),
            baseline_manifest,
            "manifest changed after {mode} fault"
        );
        assert_eq!(
            fs::read(target_dir.join("bin/autonix-counter")).unwrap(),
            baseline_elf,
            "elf changed after {mode} fault"
        );
        assert_eq!(
            fs::read(&rel_path).unwrap(),
            baseline_rel,
            "release.json changed after {mode} fault"
        );
        verify_package_dir_for_target(&target_dir, Some(&rel_v1), PackageTarget::SparkArm64Dev)
            .unwrap();
    }

    // Clean recovery to v2 succeeds and matches both package and release file.
    let (_, rel_v2) = finalize_package_atomic_for_target(
        &tmp.path().join("staging-v2-ok"),
        &target_dir,
        &rel_path,
        "counter",
        &elf_v2,
        &rec_arm,
        None,
        PackageTarget::SparkArm64Dev,
    )
    .unwrap();
    let disk_rel: ReleaseIdentity = serde_json::from_slice(&fs::read(&rel_path).unwrap()).unwrap();
    assert_eq!(disk_rel, rel_v2);
    assert_ne!(rel_v2.elf_sha256, rel_v1.elf_sha256);
    verify_package_dir_for_target(&target_dir, Some(&disk_rel), PackageTarget::SparkArm64Dev)
        .unwrap();
}
