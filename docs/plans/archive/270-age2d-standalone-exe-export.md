# Plan 270: AGE 2D Native Self-Booting Standalone `.exe` Export (`AGEEXE01`)

> **Status**: Done
> **Repo**: `d:\autostack\auto-ui` (`plan-270`)

## Goals & Deliverables
1. **Self-booting Embedded-PCK Loader (`agp/src/assets/vfs.rs`, `agp/src/assets/mod.rs`)**:
   - Added `AGE_EXE_TRAILER_MAGIC = b"AGEEXE01"` (`[offset: u64 LE | size: u64 LE | b"AGEEXE01"]`, 24 bytes), `PckAssetSource::from_embedded_exe(&Path)`, and `strip_embedded_pck_len(&[u8])`.
2. **Zero-Flag Runtime Boot (`window2d/mod.rs` & `bin/age-2d-window.rs`)**:
   - Added `Window2dSession::load_embedded_pck(source)`.
   - When `age-2d-window.exe` or an exported standalone `.exe` runs with no `--project`/`--pck`: inspects `env::current_exe()` for an embedded `AGEEXE01` payload and boots directly into interactive `--window` mode (or runs `--script` headlessly), falling back to a sibling `project.json`.
3. **One-Step Packager + Studio CLI/UI Export (`studio2d/packager.rs`, `studio_ui.rs`, `session.rs`, `bin/age-2d-studio.rs`)**:
   - Added `PckPackager::export_standalone_exe` + `PckPackager::find_runtime_template_exe`, excluding `.git`, `target`, `runner`, `saves`, `out`, `out_web`, `*.exe`, `*.pck`, `*.rs`, `Cargo.toml`, `Cargo.lock`.
   - Wired `age-2d-studio --project <dir> --export-exe <Out.exe>`, Studio toolbar `Export .exe` button (`top_row2`, preserving `dock_top_h == 80.0`), and `Studio2dAction::ExportStandaloneExe`.

## Verification Summary
- `cargo test --manifest-path crates/autographics-prototype/Cargo.toml --lib vfs::`: 3 passed, 0 failed.
- `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --lib packager::`: passed (`export_standalone_exe_roundtrip_and_zero_rust` + `pck_packager_packs_and_verifies_deterministic_roundtrip`).
- `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --lib studio2d::`: 30 passed, 0 failed.
- `cargo build --manifest-path crates/autographics-auto-driver/Cargo.toml --release --bin age-2d-studio --bin age-2d-window`: succeeded with 0 warnings in touched files.
