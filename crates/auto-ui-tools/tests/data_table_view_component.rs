use std::fs;
use std::path::{Path, PathBuf};

const DEMO: &str = "examples/data-table-view";
const PACKAGES: [(&str, &[&str]); 2] = [
    (
        "data-table-view",
        &[
            "package.at",
            "pac.at",
            "data_table_view.at",
            "table_data.at",
        ],
    ),
    (
        "pagination",
        &["package.at", "pac.at", "pagination_control.at"],
    ),
];

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn check_compatibility_names() {
    let aura = fs::read_to_string(source().join("crates/auto-ui-compiler/schema/aura.at")).unwrap();
    assert!(
        aura.contains("datatable"),
        "the existing registration is required"
    );
    assert!(
        !aura.contains("DataTableView"),
        "the package must not shadow a builtin"
    );
}

#[test]
fn generates_the_relocated_package_closure() {
    let scratch = std::env::var_os("PLAN127_ARTIFACT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&scratch).unwrap();
    let temp = tempfile::tempdir_in(scratch).unwrap();
    let app = temp.path().join(DEMO);
    fs::create_dir_all(app.join("src/front")).unwrap();
    for file in ["pac.at", "src/front/app.at"] {
        fs::copy(source().join(DEMO).join(file), app.join(file)).unwrap();
    }
    for (package, files) in PACKAGES {
        let target = temp.path().join("packages").join(package);
        fs::create_dir_all(&target).unwrap();
        for file in files {
            fs::copy(
                source().join("packages").join(package).join(file),
                target.join(file),
            )
            .unwrap();
        }
    }
    let descriptor = auto_project_model::parse_file(&app.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&app, &request).unwrap();
    project.output_dir = app.join("gen/front/vue");
    project
        .generate()
        .expect("the relocated Vue closure should generate");
    let vue =
        fs::read_to_string(project.output_dir.join("src/components/DataTableView.vue")).unwrap();
    let manifest = fs::read_to_string(project.output_dir.join("package.json")).unwrap();
    for expected in [
        "emit('sortRequested',",
        "emit('selectionRequested',",
        "emit('pageRequested',",
        ":aria-sort=",
        ":aria-pressed=",
        "PaginationControl.vue",
    ] {
        assert!(
            vue.contains(expected),
            "generated DataTableView is missing {expected}"
        );
    }
    assert!(project
        .output_dir
        .join("src/components/PaginationControl.vue")
        .is_file());
    assert!(manifest.contains("@vueuse/core"));
    check_compatibility_names();
}

#[test]
fn formal_component_emits_the_native_model() {
    let source = source().join("packages/data-table-view/data_table_view.at");
    let rust = auto_ui_compiler::pipeline::ui_build(source.to_str().unwrap(), "ui", "rust", None)
        .expect("native code generation should admit DataTableView");
    assert!(rust.contains("pub struct DataTableView"));
    assert!(rust.contains("impl Component for DataTableView"));
}
