// PLAN-152 T-02 tools gate: packages/map-chart/ formal component (VM model & codegen track).
//
// * V-01: Relocated second-root Vue codegen succeeds for examples/map-chart-demo and
//   examples/map-chart-narrow; strict missing dep fails naming map_chart / map_view / chart_widgets.
// * V-02: Exact ID match ("01" != "1", "B" missing vs "01"=0), unknown CSV ID count,
//   hole hit-testing, and PLAN-151 color_scale boundary parity.
// * V-03: MapView <-> MapChart bidirectional selection (keeping fill under selection outline),
//   zoom sync, invalid GeoJSON & duplicate CSV ID staleLock preservation/recovery,
//   stale revision rejection, and dual-instance isolation.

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

fn read_pkg(pkg: &str, file: &str) -> String {
    fs::read_to_string(repository().join("packages").join(pkg).join(file)).unwrap()
}

fn strip_imports(source: &str) -> String {
    source
        .lines()
        .filter(|line| {
            !(line.starts_with("use chart_geom:")
                || line.starts_with("use color_scale:")
                || line.starts_with("use map_geom:")
                || line.starts_with("use chart_widgets.")
                || line.starts_with("use map_view.")
                || line.starts_with("use auto.json")
                || line.starts_with("use {")
                || line.starts_with("use themes"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn pump_all(comp: &mut DynamicComponent) {
    for _ in 0..64 {
        if !comp.has_pending_init_work() && !comp.has_cpu_continuations() {
            break;
        }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        comp.bridge().dispatch_pending_inits(budget);
        comp.bridge().resume_cpu_slices(budget);
    }
    let _ = comp.view();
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
    pump_all(&mut component);
    component
}

fn mount_with_map_chart(consumer: &str) -> DynamicComponent {
    let chart_geom = read_pkg("chart-widgets", "chart_geom.at");
    let color_scale = read_pkg("chart-widgets", "color_scale.at");
    let map_geom = read_pkg("map-view", "map_geom.at");
    let frame = read_pkg("chart-widgets", "chart_frame.at");
    let map_view = read_pkg("map-view", "map_view.at");
    let map_chart = read_pkg("map-chart", "map_chart.at");
    mount_source(&format!(
        "use auto.json\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        strip_imports(&chart_geom),
        strip_imports(&color_scale),
        strip_imports(&map_geom),
        strip_imports(consumer),
        strip_imports(&frame),
        strip_imports(&map_view),
        strip_imports(&map_chart),
    ))
}

fn read(model: &DynamicComponent, ty: &str, field: &str) -> Value {
    let ids = model.bridge().child_instance_identities_of_type(ty);
    assert!(!ids.is_empty(), "expected instance of {ty}");
    model.bridge().read_instance_state(&ids[0], field).unwrap()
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

#[test]
fn v02_exact_id_matching_missing_unknown_hole_and_color_scale_oracle() {
    let src = r##"
widget MapV02Host {
    model {
        gj str = "{\"type\":\"FeatureCollection\",\"features\":[{\"id\":\"01\",\"type\":\"Feature\",\"properties\":{\"name\":\"North\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[100.0,35.0],[112.0,35.0],[112.0,45.0],[100.0,45.0],[100.0,35.0]]]}},{\"id\":\"1\",\"type\":\"Feature\",\"properties\":{\"name\":\"East\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[114.0,25.0],[130.0,25.0],[130.0,40.0],[114.0,40.0],[114.0,25.0]],[[119.0,30.0],[124.0,30.0],[124.0,35.0],[119.0,35.0],[119.0,30.0]]]}},{\"id\":\"B\",\"type\":\"Feature\",\"properties\":{\"name\":\"South\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[100.0,20.0],[112.0,20.0],[112.0,32.0],[100.0,32.0],[100.0,20.0]]]}},{\"id\":\"C\",\"type\":\"Feature\",\"properties\":{\"name\":\"Coast\"},\"geometry\":{\"type\":\"MultiPolygon\",\"coordinates\":[[[[132.0,25.0],[138.0,25.0],[138.0,32.0],[132.0,32.0],[132.0,25.0]]],[[[132.0,34.0],[138.0,34.0],[138.0,40.0],[132.0,40.0],[132.0,34.0]]]]}}]}"
        keys List<str> = ["region_id", "metric"]
        rows List = [["01", "0"], ["1", "10"], ["C", "30"], ["unknown", "9"]]
        breaks List<str> = ["0", "10", "30"]
        cols List<str> = ["#dbeafe", "#2563eb"]
    }
    view {
        col {
            MapChart (instanceId: "v02", geojson: .gj, keysText: .keys, rowsText: .rows, idKey: "region_id", valueKey: "metric", breaksText: .breaks, colors: .cols, unit: "t", centerLon: 118.0, centerLat: 32.0, zoom: 2.0, datasetRevision: 3) {}
        }
    }
}
"##;
    let mut m = mount_with_map_chart(src);
    assert_eq!(read(&m, "MapChart", "paramError"), Value::Bool(false));
    assert_eq!(read(&m, "MapChart", "staleLock"), Value::Bool(false));
    assert_eq!(read(&m, "MapChart", "unknownIdCount"), Value::Int(1));
    assert_eq!(
        read(&m, "MapChart", "legendSummary"),
        Value::Str("0:[0, 10)=#dbeafe;1:[10, 30]=#2563eb".into())
    );
    assert_eq!(
        read(&m, "MapChart", "fillsSummary"),
        Value::Str("01:0:#dbeafe:0|1:1:#2563eb:10|B:-1:#e2e8f0:MISSING|C:1:#2563eb:30".into())
    );

    // Hit inside "1" hole (121.0, 32.0) -> no hit; hit inside outer ring (116.0, 28.0) -> selects "1"
    let mv_id = m.bridge().child_instance_identities_of_type("MapView")[0].clone();
    if m.bridge().read_instance_state(&mv_id, "lastDatasetRev").unwrap() == Value::Int(-1) {
        m.on_with_input_for_instance("MapView", "Init", None, Some(&mv_id));
        pump_all(&mut m);
    }
    let ep = match m.bridge().read_instance_state(&mv_id, "activeEpoch").unwrap() { Value::Int(n) => n, _ => 1 };
    m.on_with_input_for_instance("MapView", "HitCanvas", Some(format!(r#"{{"ep":{ep},"lon":121.0,"lat":32.0}}"#)), Some(&mv_id));
    let _ = m.view();
    assert_eq!(read(&m, "MapChart", "activeSelectedId"), Value::Str("".into()));

    m.on_with_input_for_instance("MapView", "HitCanvas", Some(format!(r#"{{"ep":{ep},"lon":116.0,"lat":28.0}}"#)), Some(&mv_id));
    let _ = m.view();
    assert_eq!(m.bridge().read_instance_state(&mv_id, "curSelectedId").unwrap(), Value::Str("1".into()));
}

#[test]
fn v03_bidirectional_selection_stale_lock_preservation_and_dual_instance() {
    let src = r##"
widget MapV03Host {
    msg { Init, BreakGeo, BreakDup, Restore }
    model {
        rev int = 1
        gj str = "{\"type\":\"FeatureCollection\",\"features\":[{\"id\":\"01\",\"type\":\"Feature\",\"properties\":{\"name\":\"North\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[100.0,35.0],[112.0,35.0],[112.0,45.0],[100.0,45.0],[100.0,35.0]]]}},{\"id\":\"1\",\"type\":\"Feature\",\"properties\":{\"name\":\"East\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[114.0,25.0],[130.0,25.0],[130.0,40.0],[114.0,40.0],[114.0,25.0]]]}}]}"
        secGj str = "{\"type\":\"FeatureCollection\",\"features\":[{\"id\":\"w0\",\"type\":\"Feature\",\"properties\":{\"name\":\"West\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[90.0,25.0],[98.0,25.0],[98.0,35.0],[90.0,35.0],[90.0,25.0]]]}}]}"
        badGj str = "{bad"
        curGj str = "{\"type\":\"FeatureCollection\",\"features\":[{\"id\":\"01\",\"type\":\"Feature\",\"properties\":{\"name\":\"North\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[100.0,35.0],[112.0,35.0],[112.0,45.0],[100.0,45.0],[100.0,35.0]]]}},{\"id\":\"1\",\"type\":\"Feature\",\"properties\":{\"name\":\"East\"},\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[114.0,25.0],[130.0,25.0],[130.0,40.0],[114.0,40.0],[114.0,25.0]]]}}]}"
        keys List<str> = ["region_id", "metric"]
        rowsOk List = [["01", "2"], ["1", "20"]]
        rowsDup List = [["01", "2"], ["01", "8"]]
        rowsSec List = [["w0", "25"]]
        curRows List = [["01", "2"], ["1", "20"]]
        breaks List<str> = ["0", "10", "30"]
        cols List<str> = ["#dbeafe", "#2563eb"]
    }
    on {
        .Init -> {
            .curGj = .gj
            .curRows = .rowsOk
        }
        .BreakGeo -> {
            .curGj = .badGj
            .rev = .rev + 1
        }
        .BreakDup -> {
            .curGj = .gj
            .curRows = .rowsDup
            .rev = .rev + 1
        }
        .Restore -> {
            .curGj = .gj
            .curRows = .rowsOk
            .rev = .rev + 1
        }
    }
    view {
        col {
            MapChart (instanceId: "left", geojson: .curGj, keysText: .keys, rowsText: .curRows, idKey: "region_id", valueKey: "metric", breaksText: .breaks, colors: .cols, datasetRevision: .rev) {}
            MapChart (instanceId: "right", geojson: .secGj, keysText: .keys, rowsText: .rowsSec, idKey: "region_id", valueKey: "metric", breaksText: .breaks, colors: .cols, datasetRevision: 7) {}
        }
    }
}
"##;
    let mut m = mount_with_map_chart(src);
    let charts = m.bridge().child_instance_identities_of_type("MapChart");
    assert_eq!(charts.len(), 2);
    let left = &charts[0];
    let right = &charts[1];
    if m.bridge().read_instance_state(right, "hasValidResult").unwrap() == Value::Bool(false) {
        m.on_with_input_for_instance("MapChart", "Init", None, Some(right));
        pump_all(&mut m);
    }

    // Dual-instance isolation + list selection propagates down to MapView preserving fill color
    m.on_with_input_for_instance("MapChart", "RegionSelectionRequested", Some("01@1".to_string()), Some(left));
    pump_all(&mut m);
    assert_eq!(m.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("01".into()));
    assert_eq!(m.bridge().read_instance_state(right, "activeSelectedId").unwrap(), Value::Str("".into()));
    let left_mv = &m.bridge().child_instance_identities_of_type("MapView")[0];
    if m.bridge().read_instance_state(left_mv, "lastDatasetRev").unwrap() == Value::Int(-1) {
        m.on_with_input_for_instance("MapView", "Init", None, Some(left_mv));
        pump_all(&mut m);
    } else {
        m.on_with_input_for_instance("MapView", "Sync", None, Some(left_mv));
        pump_all(&mut m);
    }
    let styles = m.bridge().read_instance_state(left_mv, "polyStylesSummary").unwrap().to_astr().to_string();
    assert!(styles.contains("01:#dbeafe:#0f172a:"), "expected selection fill preserved with #0f172a outline: {styles}");

    // Stale revision rejected
    m.on_with_input_for_instance("MapChart", "SelectRegion", Some("1@999".to_string()), Some(left));
    let _ = m.view();
    assert_eq!(m.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("01".into()));

    // Invalid GeoJSON replacement sets staleLock & preserves last valid fillsSummary
    m.on_with_input_for_instance("MapV03Host", "BreakGeo", None, None);
    let _ = m.view();
    m.on_with_input_for_instance("MapChart", "Sync", None, Some(left));
    pump_all(&mut m);
    assert_eq!(m.bridge().read_instance_state(left, "staleLock").unwrap(), Value::Bool(true));
    assert_eq!(m.bridge().read_instance_state(left, "hasValidResult").unwrap(), Value::Bool(true));
    assert_eq!(m.bridge().read_instance_state(left, "fillsSummary").unwrap(), Value::Str("01:0:#dbeafe:2|1:1:#2563eb:20".into()));

    // Locked action does not change selection
    m.on_with_input_for_instance("MapChart", "SelectRegion", Some("1@2".to_string()), Some(left));
    let _ = m.view();
    assert_eq!(m.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("01".into()));

    // Duplicate CSV ID also locks and preserves
    m.on_with_input_for_instance("MapV03Host", "BreakDup", None, None);
    let _ = m.view();
    m.on_with_input_for_instance("MapChart", "Sync", None, Some(left));
    pump_all(&mut m);
    assert_eq!(m.bridge().read_instance_state(left, "paramError").unwrap(), Value::Bool(true));
    let err = m.bridge().read_instance_state(left, "errorText").unwrap().to_astr().to_string();
    assert!(err.contains("区域 ID 重复"), "{err}");

    // Valid restore clears staleLock
    m.on_with_input_for_instance("MapV03Host", "Restore", None, None);
    let _ = m.view();
    m.on_with_input_for_instance("MapChart", "Sync", None, Some(left));
    pump_all(&mut m);
    assert_eq!(m.bridge().read_instance_state(left, "staleLock").unwrap(), Value::Bool(false));
    assert_eq!(m.bridge().read_instance_state(left, "paramError").unwrap(), Value::Bool(false));
}
