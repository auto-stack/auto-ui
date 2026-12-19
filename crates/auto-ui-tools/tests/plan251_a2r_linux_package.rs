//! PLAN-251 (M3 W2 B03): Checked ACE A2R Linux app package tests (V-01..V-05 host).

use auto_ui_tools::a2r_linux_pkg::{
    collect_canonical_source_manifest, emit_checked_a2r_linux_crate, promote_package_atomic,
    stage_package_dir, verify_package_dir,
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

fn minimal_elf64_x86_64(tag: u8) -> Vec<u8> {
    let mut bytes = vec![tag; 128];
    bytes[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
    bytes[4] = 2; // ELFCLASS64
    bytes[5] = 1; // ELFDATA2LSB
    bytes[6] = 1; // EV_CURRENT
    bytes[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN
    bytes[18..20].copy_from_slice(&0x3eu16.to_le_bytes()); // EM_X86_64
    bytes
}

#[test]
fn v01_v02_checked_a2r_emits_verbatim_business_and_distinguishes_inc_from_inline() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();

    // 1. ace-node-counter emits verbatim a2r_biz + handlers
    let node_counter = ws.join("examples/ui/ace-node-counter");
    let out_node = tmp.path().join("crate-node-counter");
    let rec_node = emit_checked_a2r_linux_crate(&node_counter, "node-counter", &out_node, &[], &ws)
        .expect("ace-node-counter should emit via ACE A2R");
    let node_lib = fs::read_to_string(out_node.join("a2r_biz/src/lib.rs")).unwrap();
    assert!(node_lib.contains("a2r.init.v1"));
    assert!(rec_node.handlers.iter().any(|h| h.msg == "Inc"));
    assert!(rec_node.handlers.iter().any(|h| h.msg == "Dec"));
    assert!(rec_node.handlers.iter().any(|h| h.msg == "Reset"));

    // 2. 002-counter emits explicit handlers + bind shortcuts + inline view lambdas
    let orig_002 = ws.join("examples/ui/002-counter");
    let out_002 = tmp.path().join("crate-002-orig");
    let rec_orig = emit_checked_a2r_linux_crate(&orig_002, "counter", &out_002, &[], &ws)
        .expect("002-counter should emit via ACE A2R");
    let main_rs_002 = fs::read_to_string(out_002.join("src/main.rs")).unwrap();
    assert!(
        rec_orig.shortcuts.iter().any(|(k, m)| k == "ArrowUp" && m == "Inc"),
        "bind ArrowUp->Inc must be preserved: {:?}",
        rec_orig.shortcuts
    );
    assert!(rec_orig.handlers.iter().any(|h| h.msg == "Inc"));
    assert!(
        rec_orig
            .handlers
            .iter()
            .any(|h| h.msg.starts_with("__age_view_lambda_")),
        "inline view lambdas must be distinct handlers from Inc"
    );
    assert!(main_rs_002.contains("use a2r_biz as _;"));
    assert!(!main_rs_002.contains("use auto_lang"));

    // 3. Isolated copy mutating ONLY `.Inc -> { .count += 2 }` changes source_sha256
    //    and a2r_lib_rs_sha256, proving `.Inc` and inline `+` are distinct ACE paths.
    let copy_002 = tmp.path().join("002-copy");
    copy_dir_all(&orig_002, &copy_002);
    // Re-point relative dep `themes` in copied pac.at to the real themes dir
    let themes_abs = ws
        .join("packages/themes")
        .to_string_lossy()
        .replace('\\', "/");
    let pac = fs::read_to_string(copy_002.join("pac.at")).unwrap();
    fs::write(
        copy_002.join("pac.at"),
        pac.replace("../../../packages/themes", &themes_abs),
    )
    .unwrap();
    let app_at_path = copy_002.join("src/front/app.at");
    let app_at = fs::read_to_string(&app_at_path).unwrap();
    let mutated_app = app_at.replace(".Inc -> { .count += 1 }", ".Inc -> { .count += 2 }");
    assert_ne!(app_at, mutated_app);
    fs::write(&app_at_path, mutated_app).unwrap();

    let out_inc2 = tmp.path().join("crate-002-inc2");
    let rec_inc2 = emit_checked_a2r_linux_crate(&copy_002, "counter", &out_inc2, &[], &ws)
        .expect("mutated 002-counter should emit");
    assert_ne!(rec_orig.source_sha256, rec_inc2.source_sha256);
    assert_ne!(rec_orig.a2r_lib_rs_sha256, rec_inc2.a2r_lib_rs_sha256);

    // 4. Semantic error fails before touching output directory
    fs::write(
        &app_at_path,
        "widget Broken { msg { Go } model { var count int = 0 } view { text \"x\" } on { .Go -> { .missing = 1 } } }\n",
    )
    .unwrap();
    let out_broken = tmp.path().join("crate-broken");
    let err = emit_checked_a2r_linux_crate(&copy_002, "broken", &out_broken, &[], &ws)
        .err()
        .expect("semantic error must fail closed before emit");
    assert!(err.contains("missing") || err.contains("source."), "err={err}");
    assert!(!out_broken.exists(), "failed check must leave zero output");
}

#[test]
fn v03_multi_unit_service_fixture_tracks_dependency_changes() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let fixture_src = ws.join("crates/auto-ui-tools/tests/fixtures/plan251_service_counter");
    let proj_copy = tmp.path().join("svc-copy");
    copy_dir_all(&fixture_src, &proj_copy);

    let out_a = tmp.path().join("crate-svc-a");
    let rec_a = emit_checked_a2r_linux_crate(
        &proj_copy,
        "service-counter",
        &out_a,
        &["counter-api".to_string()],
        &ws,
    )
    .expect("2-unit service counter should emit via ACE package lane");
    let lib_a = fs::read_to_string(out_a.join("a2r_biz/src/lib.rs")).unwrap();
    assert!(lib_a.contains("a2r.http.bind.v1"));
    assert!(lib_a.contains("format_prefix"));
    assert_eq!(rec_a.services, vec!["counter-api".to_string()]);

    // Mutate only the sibling helper unit -> source_sha256 and lib_rs must change!
    let helper_path = proj_copy.join("src/front/helper.at");
    let helper = fs::read_to_string(&helper_path).unwrap();
    fs::write(&helper_path, helper.replace("\"Service\"", "\"RemoteSvc\"")).unwrap();

    let manifest_b = collect_canonical_source_manifest(&proj_copy).unwrap();
    assert_ne!(rec_a.source_sha256, manifest_b.source_sha256);

    let out_b = tmp.path().join("crate-svc-b");
    let rec_b = emit_checked_a2r_linux_crate(
        &proj_copy,
        "service-counter",
        &out_b,
        &["counter-api".to_string()],
        &ws,
    )
    .expect("updated 2-unit service counter emits");
    assert_ne!(rec_a.a2r_lib_rs_sha256, rec_b.a2r_lib_rs_sha256);
}

#[test]
fn v04_v05_verifier_mutations_and_atomic_promote_rollback() {
    let ws = workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let node_counter = ws.join("examples/ui/ace-node-counter");
    let crate_dir = tmp.path().join("crate");
    let rec = emit_checked_a2r_linux_crate(&node_counter, "counter", &crate_dir, &[], &ws)
        .expect("emit node counter");

    let elf_v1 = tmp.path().join("autonix-counter-v1");
    fs::write(&elf_v1, minimal_elf64_x86_64(1)).unwrap();
    let staging_v1 = tmp.path().join("staging-v1");
    let target_dir = tmp.path().join("installed/counter");

    let (_, rel_v1) = stage_package_dir(&staging_v1, "counter", &elf_v1, &rec).unwrap();
    promote_package_atomic(&staging_v1, &target_dir, Some(&rel_v1), None).unwrap();
    let verified = verify_package_dir(&target_dir, Some(&rel_v1)).unwrap();
    assert_eq!(verified.app_id, "counter");

    let baseline_manifest_bytes = fs::read(target_dir.join("package-manifest.json")).unwrap();
    let baseline_elf_bytes = fs::read(target_dir.join("bin/autonix-counter")).unwrap();

    for status in ["spark-arm64-dev-unsigned", "signed", ""] {
        let mut wrong = rel_v1.clone();
        wrong.signature_status = status.into();
        let err = verify_package_dir(&target_dir, Some(&wrong)).unwrap_err();
        assert!(err.contains("signature_status"), "{err}");
    }
    let desktop = target_dir.join("share/applications/autonix-counter.desktop");
    let original = fs::read_to_string(&desktop).unwrap();
    for broken in [
        original.replace("X-AutoOS-Engine=a2r", ""),
        original.replace("Engine=a2r", "Engine=av"),
        original.replace("Exec=autonix-counter", "Exec=autonix-counter-old"),
        format!("{original}Exec=autonix-counter\n"),
    ] {
        fs::write(&desktop, broken).unwrap();
        let err = verify_package_dir(&target_dir, Some(&rel_v1)).unwrap_err();
        assert!(err.contains("X-AutoOS-Engine") || err.contains("Exec"), "{err}");
    }
    fs::write(&desktop, original).unwrap();
    verify_package_dir(&target_dir, Some(&rel_v1)).unwrap();

    // V-04 mutation matrix: every single mutation must be rejected with clear cause.
    let mutations: [(&str, Box<dyn Fn(&Path)>); 8] = [
        (
            "bad-source-sha256",
            Box::new(|d| {
                let p = d.join("package-manifest.json");
                let mut v: serde_json::Value =
                    serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
                v["source_sha256"] = serde_json::json!("0".repeat(64));
                fs::write(p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            }),
        ),
        (
            "bad-elf-sha256",
            Box::new(|d| {
                let p = d.join("package-manifest.json");
                let mut v: serde_json::Value =
                    serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
                v["elf_sha256"] = serde_json::json!("f".repeat(64));
                fs::write(p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            }),
        ),
        (
            "wrong-arch",
            Box::new(|d| {
                let p = d.join("package-manifest.json");
                let mut v: serde_json::Value =
                    serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
                v["arch"] = serde_json::json!("aarch64");
                fs::write(p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            }),
        ),
        (
            "wrong-abi",
            Box::new(|d| {
                let p = d.join("package-manifest.json");
                let mut v: serde_json::Value =
                    serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
                v["abi"] = serde_json::json!("x86_64-unknown-linux-musl");
                fs::write(p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            }),
        ),
        (
            "traversal-entry",
            Box::new(|d| {
                let p = d.join("package-manifest.json");
                let mut v: serde_json::Value =
                    serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
                v["entry"] = serde_json::json!("../bin/autonix-counter");
                fs::write(p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            }),
        ),
        (
            "duplicate-service",
            Box::new(|d| {
                let p = d.join("package-manifest.json");
                let mut v: serde_json::Value =
                    serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
                v["services"] = serde_json::json!(["svc", "svc"]);
                fs::write(p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            }),
        ),
        (
            "corrupt-elf",
            Box::new(|d| {
                fs::write(d.join("bin/autonix-counter"), b"MZ_WINDOWS_NOT_ELF").unwrap();
            }),
        ),
        (
            "cross-app-swap",
            Box::new(|d| {
                let p = d.join("package-manifest.json");
                let mut v: serde_json::Value =
                    serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
                v["app_id"] = serde_json::json!("other-app");
                v["entry"] = serde_json::json!("bin/autonix-other-app");
                fs::write(p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            }),
        ),
    ];

    for (name, mutator) in mutations {
        let mut_dir = tmp.path().join(format!("mut-{name}"));
        copy_dir_all(&target_dir, &mut_dir);
        mutator(&mut_dir);
        let err = verify_package_dir(&mut_dir, Some(&rel_v1))
            .err()
            .unwrap_or_else(|| panic!("mutation {name} must fail verification"));
        assert!(!err.is_empty(), "empty error for {name}");
    }

    // V-05 rollback: inject verify and promote failures while target_dir exists
    let elf_v2 = tmp.path().join("autonix-counter-v2");
    fs::write(&elf_v2, minimal_elf64_x86_64(2)).unwrap();

    for mode in ["verify", "promote"] {
        let staging_v2 = tmp.path().join(format!("staging-fail-{mode}"));
        let (_, rel_v2) = stage_package_dir(&staging_v2, "counter", &elf_v2, &rec).unwrap();
        let err = promote_package_atomic(&staging_v2, &target_dir, Some(&rel_v2), Some(mode))
            .err()
            .expect("injected failure must abort promote");
        assert!(err.contains(mode), "err={err}");
        assert_eq!(
            fs::read(target_dir.join("package-manifest.json")).unwrap(),
            baseline_manifest_bytes,
            "manifest corrupted after `{mode}` failure"
        );
        assert_eq!(
            fs::read(target_dir.join("bin/autonix-counter")).unwrap(),
            baseline_elf_bytes,
            "ELF corrupted after `{mode}` failure"
        );
        verify_package_dir(&target_dir, Some(&rel_v1)).unwrap();
    }

    // Recovery: clean publish succeeds and updates to v2
    let staging_v2_ok = tmp.path().join("staging-v2-ok");
    let (_, rel_v2) = stage_package_dir(&staging_v2_ok, "counter", &elf_v2, &rec).unwrap();
    promote_package_atomic(&staging_v2_ok, &target_dir, Some(&rel_v2), None).unwrap();
    let v2 = verify_package_dir(&target_dir, Some(&rel_v2)).unwrap();
    assert_eq!(v2.elf_sha256, rel_v2.elf_sha256);
    assert_ne!(v2.elf_sha256, rel_v1.elf_sha256);
}
