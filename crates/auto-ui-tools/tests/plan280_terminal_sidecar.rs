use auto_ui_tools::a2r_linux_pkg::{
    PackageTarget, collect_canonical_source_manifest, emit_rust_ui_linux_crate_for_target,
    sha256_file,
};
use std::{fs, path::Path};

fn project(dir: &Path, source: &str) {
    fs::create_dir_all(dir.join("src/front")).unwrap();
    fs::write(
        dir.join("pac.at"),
        format!(
            r#"name: "demo"
scene: "ui"
rust_sidecar {{
    modules: ["bridge:{source}"]
    deps: ["libloading:0.8"]
}}
"#
        ),
    )
    .unwrap();
    fs::write(
        dir.join("src/front/app.at"),
        r#"widget App {
    model { var pressed int = 0 }
    msg { Key(str), Drag(float, float) }
    on {
        .Key(s) -> { .pressed = 1 }
        .Drag(x, y) -> { .pressed = x.to_int() }
    }
    view {
        terminal {
            key: "demo"
            oninput: .Key
        }
    }
}
"#,
    )
    .unwrap();
}

#[test]
fn terminal_sidecar_binds_final_source_and_native_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let output = dir.join("generated");
    project(dir, "bridge.rs");
    let bridge = dir.join("bridge.rs");
    fs::write(&bridge, "pub fn read() {}").unwrap();
    let record = emit_rust_ui_linux_crate_for_target(
        dir,
        "demo",
        &output,
        &[],
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap(),
        PackageTarget::SparkArm64Dev,
    )
    .unwrap();
    let main = output.join("src/main.rs");
    assert_eq!(record.a2r_lib_rs_sha256, sha256_file(&main).unwrap());
    let code = fs::read_to_string(main).unwrap();
    assert!(code.contains("mod bridge;"));
    assert!(code.contains("Some(AppMsg::Key(String::new()))"));
    assert!(code.contains("x as i32"));
    assert_eq!(
        fs::read(output.join("src/bridge.rs")).unwrap(),
        fs::read(&bridge).unwrap()
    );
    assert!(
        fs::read_to_string(output.join("Cargo.toml"))
            .unwrap()
            .contains("libloading")
    );
    fs::write(bridge, "pub fn changed() {}").unwrap();
    assert_ne!(
        record.source_sha256,
        collect_canonical_source_manifest(dir)
            .unwrap()
            .source_sha256
    );
}

#[test]
fn terminal_sidecar_rejects_missing_or_outside_module() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("project");
    fs::write(tmp.path().join("outside.rs"), "pub fn outside() {}").unwrap();
    for source in ["missing.rs", "../outside.rs"] {
        project(&dir, source);
        let error = collect_canonical_source_manifest(&dir).unwrap_err();
        assert!(error.contains("sidecar"), "{error}");
    }
}
