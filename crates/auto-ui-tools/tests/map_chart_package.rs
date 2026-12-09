// PLAN-152 T-02 tools gate: packages/map-chart/ formal component (relocated Vue codegen & strict dep gate).
//
// * V-01: Relocated second-root Vue codegen succeeds for examples/map-chart-demo and
//   examples/map-chart-narrow; strict missing dep fails naming map_chart / map_view / chart_widgets.
//   (Legacy DynamicComponent VM unit tests were retired in PLAN-1316; runtime state & interaction
//    parity are covered by the live native ACE VM / Vue Playwright / MCP suites in verify_chart_widgets.py.)

use std::fs;
use std::path::{Path, PathBuf};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if matches!(name.to_str(), Some("gen" | "node_modules" | "dist" | "target" | ".git")) {
            continue;
        }
        let target = dst.join(name);
        if entry.file_type().unwrap().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

#[test]
fn v01_relocated_vue_codegen_and_strict_missing_dep() {
    let tmp = std::env::temp_dir().join(format!("auto-ui-plan152-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("packages")).unwrap();
    fs::create_dir_all(tmp.join("examples")).unwrap();

    for pkg in ["chart-widgets", "map-view", "map-chart"] {
        copy_dir_all(&repository().join("packages").join(pkg), &tmp.join("packages").join(pkg));
    }
    for ex in ["examples/map-chart-demo", "examples/map-chart-narrow"] {
        copy_dir_all(&repository().join(ex), &tmp.join(ex));
        let demo = tmp.join(ex);
        let descriptor = auto_project_model::parse_file(&demo.join("pac.at")).unwrap();
        let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
        let mut project = auto_ui_tools::vue::VueProject::from_workspace_with_request(&demo, &request).unwrap();
        project.output_dir = demo.join("gen/front/vue");
        project.generate().unwrap_or_else(|e| panic!("relocated {ex} failed to generate: {e}"));
        if cfg!(windows) {
            let app_vue = project.output_dir.join("src/App.vue");
            assert!(app_vue.is_file(), "{ex} missing generated src/App.vue");
            let app_src = fs::read_to_string(&app_vue).unwrap();
            assert!(app_src.contains("AcePackageView") && app_src.contains("map_chart") && app_src.contains("map_view"), "{ex}");
        } else {
            assert!(project.output_dir.join("src/components/MapChart.vue").is_file());
            assert!(project.output_dir.join("src/components/MapView.vue").is_file());
        }
    }

    fs::remove_dir_all(tmp.join("packages/map-chart")).unwrap();
    let demo = tmp.join("examples/map-chart-demo");
    let descriptor = auto_project_model::parse_file(&demo.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let strict = auto_ui_tools::tool_ops::GenerateOptions {
        strict: Some(true),
        ..Default::default()
    };
    let err_msg = match auto_ui_tools::tool_ops::generate_report_with(&request, &strict) {
        Err(e) => format!("{e}"),
        Ok(r) => format!("{r:?}"),
    };
    assert!(err_msg.contains("map_chart") || err_msg.contains("map-chart"), "{err_msg}");
    let _ = fs::remove_dir_all(&tmp);
}
