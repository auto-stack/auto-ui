//! PLAN-276: Multi-unit `rust-ui` Linux A2R package emission for `015-notes`
//! and Linux `RenderBase::Rq` self-recursion guard.

use auto_ui_tools::a2r_linux_pkg::{
    emit_a2r_linux_crate_with_emitter, stage_package_dir, verify_package_dir, LinuxAppEmitter,
    PackageTarget,
};
use std::fs;
use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .expect("workspace root")
}

fn minimal_elf64_x86_64() -> Vec<u8> {
    let mut b = vec![0u8; 4096];
    b[0..4].copy_from_slice(b"\x7fELF");
    b[4] = 2; // ELFCLASS64
    b[5] = 1; // ELFDATA2LSB
    b[6] = 1; // EV_CURRENT
    b[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN (PIE)
    b[18..20].copy_from_slice(&62u16.to_le_bytes()); // EM_X86_64
    b[20..24].copy_from_slice(&1u32.to_le_bytes());
    b[24..32].copy_from_slice(&0x1000u64.to_le_bytes()); // e_entry
    b[32..40].copy_from_slice(&64u64.to_le_bytes()); // e_phoff
    b[52..54].copy_from_slice(&64u16.to_le_bytes()); // e_ehsize
    b[54..56].copy_from_slice(&56u16.to_le_bytes()); // e_phentsize
    b[56..58].copy_from_slice(&2u16.to_le_bytes()); // e_phnum
    // PT_LOAD
    b[64..68].copy_from_slice(&1u32.to_le_bytes());
    b[68..72].copy_from_slice(&5u32.to_le_bytes());
    b[80..88].copy_from_slice(&0x1000u64.to_le_bytes());
    b[88..96].copy_from_slice(&0x1000u64.to_le_bytes());
    b[96..104].copy_from_slice(&0x100u64.to_le_bytes());
    b[104..112].copy_from_slice(&0x100u64.to_le_bytes());
    // PT_INTERP
    let off = 64 + 56;
    b[off..off + 4].copy_from_slice(&3u32.to_le_bytes());
    b[off + 8..off + 16].copy_from_slice(&0x200u64.to_le_bytes());
    b[off + 32..off + 40].copy_from_slice(&28u64.to_le_bytes());
    b[off + 40..off + 48].copy_from_slice(&28u64.to_le_bytes());
    b[0x200..0x200 + 27].copy_from_slice(b"/lib64/ld-linux-x86-64.so.2");
    b
}

#[test]
fn plan276_auto_emitter_selects_rust_ui_for_015_notes_without_mutating_source() {
    let ws = workspace_root();
    let notes = ws.join("examples/ui/015-notes");
    assert!(notes.is_dir(), "expected 015-notes fixture");
    let had_ws_before = notes.join("rust-workspace").exists();

    let tmp = tempfile::tempdir().unwrap();
    let out_crate = tmp.path().join("notes-crate");
    let (rec, used) = emit_a2r_linux_crate_with_emitter(
        &notes,
        "notes",
        &out_crate,
        &[],
        &ws,
        PackageTarget::AunixX86_64,
        LinuxAppEmitter::Auto,
    )
    .expect("015-notes should emit cleanly via auto -> rust-ui");

    assert_eq!(used, LinuxAppEmitter::RustUi);
    assert_eq!(rec.app_id, "notes");
    assert_eq!(rec.arch, "x86_64");
    assert_eq!(rec.abi, "x86_64-unknown-linux-gnu.2.42");
    assert_eq!(
        notes.join("rust-workspace").exists(),
        had_ws_before,
        "emit must never mutate project_dir/rust-workspace"
    );

    let cargo_toml = fs::read_to_string(out_crate.join("Cargo.toml")).unwrap();
    assert!(cargo_toml.contains("name = \"autonix-notes\""));
    assert!(
        !cargo_toml.contains("linux-x11") && !cargo_toml.contains("\"x11\""),
        "AunixX86_64 notes crate must remain pure Wayland:\n{cargo_toml}"
    );

    let main_rs = fs::read_to_string(out_crate.join("src/main.rs")).unwrap();
    assert!(
        main_rs.contains("#[cfg(not(target_os = \"linux\"))]")
            && main_rs.contains("ensure_rqhost_ready"),
        "Linux precompiled rust-ui binary must guard ensure_rqhost_ready against self-recursion"
    );

    // Confirm OS-099 stage + verify accepts the emitted BuildRecord & package layout.
    let fake_elf = tmp.path().join("autonix-notes");
    fs::write(&fake_elf, minimal_elf64_x86_64()).unwrap();
    let staging = tmp.path().join("staging-notes");
    let (_, rel) = stage_package_dir(&staging, "notes", &fake_elf, &rec).unwrap();
    let manifest = verify_package_dir(&staging, Some(&rel)).unwrap();
    assert_eq!(manifest.app_id, "notes");
    assert_eq!(manifest.entry, "bin/autonix-notes");
}

#[test]
fn plan276_explicit_checked_a2r_still_rejects_store_without_fallback() {
    let ws = workspace_root();
    let notes = ws.join("examples/ui/015-notes");
    let tmp = tempfile::tempdir().unwrap();
    let out_crate = tmp.path().join("notes-checked-only");
    let err = emit_a2r_linux_crate_with_emitter(
        &notes,
        "notes",
        &out_crate,
        &[],
        &ws,
        PackageTarget::AunixX86_64,
        LinuxAppEmitter::CheckedA2r,
    )
    .expect_err("explicit checked-a2r must still reject unsupported multi-unit store");
    assert!(
        err.contains("source.age.component-unsupported"),
        "unexpected error: {err}"
    );
    assert!(!Path::new(&out_crate).join("src/main.rs").exists());
}
