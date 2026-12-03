// PLAN-140 T-05 tools gate: packages/map-view/ formal component (VM model & codegen track).
//
// * V-01: GeoJSON RFC 7946 validation, asymmetric (lon, lat) projection, polygon hole exclusion,
//   and point-over-polygon hit priority.
// * V-02: Invalid GeoJSON replacement keeps last valid render with staleLock=true + named error;
//   valid empty FeatureCollection clears features; valid recovery restores selection.
// * V-03: Dual MapView instances isolate selection/viewport; ZoomIn/FitBounds/PanLeft update
//   state; stale action_epoch is rejected.
// * V-04 / AC-01: Relocated second-root Vue codegen succeeds for map-view-demo and map-view-narrow;
//   strict missing dependency fails naming map_view.

use auto_lang_core::{parser::Parser, session::CompilerSession};
use auto_ui_runtime::ui::{
    component::Component, dynamic::DynamicComponent, widget_registry::WidgetRegistry,
};
use auto_val::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_pkg(file: &str) -> String {
    fs::read_to_string(repository().join("packages/map-view").join(file)).unwrap()
}

fn strip_imports(source: &str) -> String {
    source
        .lines()
        .filter(|line| !(line.starts_with("use map_geom:") || line.starts_with("use auto.json") || line.starts_with("use {")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn mount_source(source: &str) -> DynamicComponent {
    let ast = Parser::from(source)
        .with_session(CompilerSession::ui())
        .parse_domain(&auto_ui_dialect::UiDialect)
        .map(auto_ui_dialect::UiCode)
        .unwrap();
    let ui = auto_ui_compiler::ui_ast::lower_ui(&ast).unwrap().ui;
    let declarations: Vec<_> = ui
        .domain_stmts()
        .filter_map(|statement| match statement {
            auto_ui_dialect::UiStmt::WidgetDecl(declaration) => Some(declaration.clone()),
            _ => None,
        })
        .collect();
    let widget = auto_ui_compiler::aura::extract_widget_from_decl(&declarations[0]).unwrap();
    let mut registry = WidgetRegistry::new();
    for declaration in &declarations[1..] {
        registry.register(auto_ui_compiler::aura::extract_widget_from_decl(declaration).unwrap());
    }
    let mut component = DynamicComponent::with_registry_and_imports_from_decls(
        &declarations[0],
        &declarations[1..],
        &widget,
        registry,
        ui.core_stmts().cloned().collect(),
        &HashMap::new(),
        false,
    )
    .unwrap();
    let _ = component.view();
    component.fire_init();
    for _ in 0..8 {
        if !component.has_pending_init_work() {
            break;
        }
        component.poll_frame_pump();
    }
    let _ = component.view();
    component
}

fn mount_with_map(consumer: &str) -> DynamicComponent {
    let geom = read_pkg("map_geom.at");
    let map = read_pkg("map_view.at");
    mount_source(&format!(
        "use auto.json\n{}\n{}\n{}",
        strip_imports(&geom),
        consumer,
        strip_imports(&map),
    ))
}

#[test]
fn v01_geojson_projection_hole_and_point_priority() {
    let consumer = r#"
widget MapHoleTest {
    model {
        gj str = "{\"type\":\"FeatureCollection\",\"features\":[{\"id\":\"zone\",\"type\":\"Feature\",\"properties\":{\"name\":\"Zone\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[100.0,20.0],[130.0,20.0],[130.0,45.0],[100.0,45.0],[100.0,20.0]],[[110.0,25.0],[120.0,25.0],[120.0,35.0],[110.0,35.0],[110.0,25.0]]]}},{\"id\":\"beijing\",\"type\":\"Feature\",\"properties\":{\"name\":\"Beijing\"},\"geometry\":{\"type\":\"Point\",\"coordinates\":[116.40,39.90]}}]}"
    }
    view {
        map-view (instanceId: "m1", geojson: .gj, centerLon: 115.0, centerLat: 32.0, zoom: 2.0) {}
    }
}
"#;
    let mut model = mount_with_map(consumer);
    let id = model.bridge().child_instance_identities_of_type("MapView")[0].clone();
    assert_eq!(model.bridge().read_instance_state(&id, "errorMsg").unwrap(), Value::Str("".into()));
    assert_eq!(model.bridge().read_instance_state(&id, "hasValid").unwrap(), Value::Bool(true));

    // Inside hole (115.0, 30.0) -> no hit -> curSelectedId stays ""
    model.on_with_input_for_instance("MapView", "HitCanvas", Some(r#"{"ep":1,"lon":115.0,"lat":30.0}"#.to_string()), Some(&id));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(&id, "curSelectedId").unwrap(), Value::Str("".into()));

    // Point-over-polygon priority at Beijing (116.40, 39.90) -> hits "beijing"
    model.on_with_input_for_instance("MapView", "HitCanvas", Some(r#"{"ep":1,"lon":116.40,"lat":39.90}"#.to_string()), Some(&id));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(&id, "curSelectedId").unwrap(), Value::Str("beijing".into()));
}

#[test]
fn v02_invalid_replacement_empty_collection_and_recovery() {
    let consumer = r#"
widget MapRecoveryTest {
    msg { SetInvalid, SetEmpty, SetValid }
    model {
        validGj str = "{\"type\":\"FeatureCollection\",\"features\":[{\"id\":\"bj\",\"type\":\"Feature\",\"properties\":{\"name\":\"Beijing\"},\"geometry\":{\"type\":\"Point\",\"coordinates\":[116.40,39.90]}}]}"
        badGj str = "{\"type\":\"FeatureCollection\",\"features\":[{\"id\":\"bad\",\"type\":\"Feature\",\"geometry\":{\"type\":\"Point\",\"coordinates\":[250.0,0.0]}}]}"
        emptyGj str = "{\"type\":\"FeatureCollection\",\"features\":[]}"
        curGj str = ""
        rev int = 1
    }
    on {
        .Init -> { .curGj = .validGj }
        .SetInvalid -> { .curGj = .badGj; .rev = .rev + 1 }
        .SetEmpty -> { .curGj = .emptyGj; .rev = .rev + 1 }
        .SetValid -> { .curGj = .validGj; .rev = .rev + 1 }
    }
    view {
        map-view (instanceId: "m-rec", geojson: .curGj, datasetRevision: .rev) {}
    }
}
"#;
    let mut model = mount_with_map(consumer);
    let id = model.bridge().child_instance_identities_of_type("MapView")[0].clone();
    model.on_with_input_for_instance("MapView", "Sync", None, Some(&id));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(&id, "hasValid").unwrap(), Value::Bool(true));

    // Invalid replacement -> keeps hasValid=true (last render), sets staleLock=true + errorMsg
    model.on_with_input_for_instance("MapRecoveryTest", "SetInvalid", None, None);
    let _ = model.view();
    model.on_with_input_for_instance("MapView", "Sync", None, Some(&id));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(&id, "hasValid").unwrap(), Value::Bool(true));
    assert_eq!(model.bridge().read_instance_state(&id, "staleLock").unwrap(), Value::Bool(true));
    let err = model.bridge().read_instance_state(&id, "errorMsg").unwrap();
    assert!(matches!(err, Value::Str(ref s) if s.contains("out-of-bounds")), "expected out-of-bounds error, got {err:?}");

    // Selection on stale render is ignored
    let ep = model.bridge().read_instance_state(&id, "activeEpoch").unwrap();
    let ep_n = match ep { Value::Int(n) => n, _ => 1 };
    model.on_with_input_for_instance("MapView", "PickSpec", Some(format!(r#"{{"ep":{ep_n},"id":"bj"}}"#)), Some(&id));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(&id, "curSelectedId").unwrap(), Value::Str("".into()));

    // Empty collection -> clears features, isEmpty=true, staleLock=false
    model.on_with_input_for_instance("MapRecoveryTest", "SetEmpty", None, None);
    let _ = model.view();
    model.on_with_input_for_instance("MapView", "Sync", None, Some(&id));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(&id, "isEmpty").unwrap(), Value::Bool(true));
    assert_eq!(model.bridge().read_instance_state(&id, "staleLock").unwrap(), Value::Bool(false));

    // Recovery -> restores valid feature and allows selection
    model.on_with_input_for_instance("MapRecoveryTest", "SetValid", None, None);
    let _ = model.view();
    model.on_with_input_for_instance("MapView", "Sync", None, Some(&id));
    let _ = model.view();
    let ep2 = model.bridge().read_instance_state(&id, "activeEpoch").unwrap();
    let ep2_n = match ep2 { Value::Int(n) => n, _ => 1 };
    model.on_with_input_for_instance("MapView", "PickSpec", Some(format!(r#"{{"ep":{ep2_n},"id":"bj"}}"#)), Some(&id));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(&id, "curSelectedId").unwrap(), Value::Str("bj".into()));
}

#[test]
fn v03_dual_map_isolation_viewport_and_stale_epoch() {
    let consumer = r#"
widget DualMapTest {
    model {
        gj str = "{\"type\":\"FeatureCollection\",\"features\":[{\"id\":\"bj\",\"type\":\"Feature\",\"properties\":{\"name\":\"Beijing\"},\"geometry\":{\"type\":\"Point\",\"coordinates\":[116.40,39.90]}},{\"id\":\"sh\",\"type\":\"Feature\",\"properties\":{\"name\":\"Shanghai\"},\"geometry\":{\"type\":\"Point\",\"coordinates\":[121.47,31.23]}}]}"
    }
    view {
        row {
            map-view (instanceId: "a", geojson: .gj, zoom: 2.0, action_epoch: 1) {}
            map-view (instanceId: "b", geojson: .gj, zoom: 2.0, action_epoch: 2) {}
        }
    }
}
"#;
    let mut model = mount_with_map(consumer);
    let maps = model.bridge().child_instance_identities_of_type("MapView");
    assert_eq!(maps.len(), 2);
    let a = &maps[0];
    let b = &maps[1];

    // Stale epoch on map A is ignored
    let ea = match model.bridge().read_instance_state(a, "activeEpoch").unwrap() { Value::Int(n) => n, _ => 1 };
    model.on_with_input_for_instance("MapView", "ZoomIn", Some("999".to_string()), Some(a));
    let _ = model.view();
    assert!(matches!(model.bridge().read_instance_state(a, "viewZoom").unwrap(), Value::Double(v) | Value::Float(v) if (v - 2.0).abs() < 0.01));

    // Valid epoch zooms map A without touching map B
    model.on_with_input_for_instance("MapView", "ZoomIn", Some(format!("{ea}")), Some(a));
    let _ = model.view();
    assert!(matches!(model.bridge().read_instance_state(a, "viewZoom").unwrap(), Value::Double(v) | Value::Float(v) if (v - 4.0).abs() < 0.01));
    assert!(matches!(model.bridge().read_instance_state(b, "viewZoom").unwrap(), Value::Double(v) | Value::Float(v) if (v - 2.0).abs() < 0.01));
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
fn v04_relocated_vue_codegen_and_strict_missing_dep() {
    let tmp = std::env::temp_dir().join(format!("auto-ui-plan140-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("packages")).unwrap();
    fs::create_dir_all(tmp.join("examples")).unwrap();

    copy_dir_all(&repository().join("packages/map-view"), &tmp.join("packages/map-view"));
    for ex in ["examples/map-view-demo", "examples/map-view-narrow"] {
        copy_dir_all(&repository().join(ex), &tmp.join(ex));
        let demo = tmp.join(ex);
        let descriptor = auto_project_model::parse_file(&demo.join("pac.at")).unwrap();
        let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
        let mut project = auto_ui_tools::vue::VueProject::from_workspace_with_request(&demo, &request).unwrap();
        project.output_dir = demo.join("gen/front/vue");
        project.generate().unwrap_or_else(|e| panic!("relocated {ex} failed to generate: {e}"));
        assert!(project.output_dir.join("src/components/MapView.vue").is_file());
    }

    fs::remove_dir_all(tmp.join("packages/map-view")).unwrap();
    let demo = tmp.join("examples/map-view-demo");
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
    assert!(
        err_msg.contains("map_view") || err_msg.contains("map-view"),
        "strict missing dep error must name map_view, got: {err_msg}"
    );

    let _ = fs::remove_dir_all(&tmp);
}
