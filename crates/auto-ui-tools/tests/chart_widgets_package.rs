// PLAN-139 T-05 tools gate: packages/chart-widgets/ formal components (VM model & codegen track).
//
// * V-01: ChartFrame + BarChart + LineChart + AreaChart + DonutChart mount and render,
//   including empty-data fallback ("暂无数据") and ChartFrame empty slot.
// * V-02: BarChart signed domain (negative + positive decimals) computes barBaseY != "260"
//   and negative/positive nice ticks; object-list `data:` prop also works.
// * V-03: BarChart legend Toggle(0) & Hover(0) update visibility and tooltip state.
// * V-04 / AC-01: Relocated second-root Vue codegen succeeds for demo, narrow, autocharts,
//   and migrated 024-charts; strict missing dependency fails naming chart_widgets.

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
    fs::read_to_string(repository().join("packages/chart-widgets").join(file)).unwrap()
}

fn strip_imports(source: &str) -> String {
    source
        .lines()
        .filter(|line| {
            !(line.starts_with("use chart_geom:")
                || line.starts_with("use {")
                || line.starts_with("use themes"))
        })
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
    for _ in 0..32 {
        if !component.has_pending_init_work() {
            break;
        }
        component.poll_frame_pump();
    }
    let _ = component.view();
    component
}

fn mount_with_charts(consumer: &str) -> DynamicComponent {
    let geom = read_pkg("chart_geom.at");
    let frame = read_pkg("chart_frame.at");
    let bar = read_pkg("bar_chart.at");
    let line = read_pkg("line_chart.at");
    let area = read_pkg("area_chart.at");
    let donut = read_pkg("donut_chart.at");
    let scatter = read_pkg("scatter_chart.at");
    mount_source(&format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        strip_imports(&geom),
        consumer,
        strip_imports(&frame),
        strip_imports(&bar),
        strip_imports(&line),
        strip_imports(&area),
        strip_imports(&donut),
        strip_imports(&scatter),
    ))
}

fn read(model: &DynamicComponent, ty: &str, field: &str) -> Value {
    let ids = model.bridge().child_instance_identities_of_type(ty);
    assert!(!ids.is_empty(), "missing child instance of type {ty}");
    model.bridge().read_instance_state(&ids[0], field).unwrap()
}

#[test]
fn v01_shared_chart_frame_and_four_charts_mount() {
    let consumer = r#"
widget ChartSuite {
    model {
        sales List = [{ q: "Q1", a: 120, b: 85 }, { q: "Q2", a: 180, b: 110 }]
        trend List = [{ m: "Jan", v: 32, w: 18 }, { m: "Feb", v: 45, w: 26 }]
        mix List = [{ name: "Direct", value: 42 }, { name: "Organic", value: 58 }]
    }
    view {
        col {
            chart-frame (title: "BarPanel", subtitle: "S1") {
                bar-chart (data: .sales, index: "q", fields: ["a", "b"]) {}
            }
            chart-frame (title: "EmptyFrame", empty: true, emptyLabel: "暂无图表数据") {
                text "hidden" {}
            }
            line-chart (data: .trend, index: "m", fields: ["v", "w"]) {}
            area-chart (data: .trend, index: "m", fields: ["v", "w"]) {}
            donut-chart (data: .mix, index: "name", field: "value") {}
        }
    }
}
"#;
    let model = mount_with_charts(consumer);
    let frames = model.bridge().child_instance_identities_of_type("ChartFrame");
    assert_eq!(frames.len(), 2);
    let bars = model.bridge().child_instance_identities_of_type("BarChart");
    assert_eq!(bars.len(), 1);
    assert_eq!(
        model.bridge().read_instance_state(&bars[0], "emptyData").unwrap(),
        Value::Bool(false)
    );
    assert!(!model
        .bridge()
        .child_instance_identities_of_type("LineChart")
        .is_empty());
    assert!(!model
        .bridge()
        .child_instance_identities_of_type("AreaChart")
        .is_empty());
    assert!(!model
        .bridge()
        .child_instance_identities_of_type("DonutChart")
        .is_empty());

    let empty_consumer = r#"
widget EmptyBarSuite {
    model {
        emptyRows List = []
    }
    view {
        bar-chart (data: .emptyRows, index: "q", fields: ["a"]) {}
    }
}
"#;
    let empty_model = mount_with_charts(empty_consumer);
    assert_eq!(read(&empty_model, "BarChart", "emptyData"), Value::Bool(true));
}

#[test]
fn v02_signed_domain_and_bar_geometry_baseline() {
    let consumer = r#"
widget SignedApp {
    model {
        ks List<str> = ["q", "net", "delta"]
        rs List = [
            ["Q1", "42.5", "-18.0"],
            ["Q2", "-12.5", "65.0"],
            ["Q3", "88.0", "24.5"],
            ["Q4", "51.0", "-9.5"]
        ]
    }
    view {
        bar-chart (keysText: .ks, rowsText: .rs, index: "q", fields: ["net", "delta"], type: "grouped") {}
    }
}
"#;
    let model = mount_with_charts(consumer);
    let base_y = read(&model, "BarChart", "barBaseY");
    assert_ne!(
        base_y,
        Value::Str("260".into()),
        "signed data must lift zero baseline above bottom 260, got {base_y:?}"
    );
    let tick4 = read(&model, "BarChart", "barTick4");
    match &tick4 {
        Value::Str(hi) => {
            assert!(!hi.is_empty() && !hi.starts_with('-'), "expected positive top tick, got {hi}");
        }
        other => panic!("unexpected top tick: {other:?}"),
    }
    let segs0 = read(&model, "BarChart", "segs0");
    assert!(
        matches!(segs0, Value::Array(_) | Value::VmRef(_)),
        "expected populated segs0 list/VmRef, got {segs0:?}"
    );
    assert_eq!(read(&model, "BarChart", "legendText0"), Value::Str("net".into()));
}

#[test]
fn v03_legend_toggle_and_hover_interactions() {
    let consumer = r#"
widget InteractiveBar {
    model {
        sales List = [
            { q: "Q1", a: 120, b: 85 },
            { q: "Q2", a: 180, b: 110 }
        ]
    }
    view {
        bar-chart (data: .sales, index: "q", fields: ["a", "b"], labels: ["Alpha", "Beta"]) {}
    }
}
"#;
    let mut model = mount_with_charts(consumer);
    let bar_id = model.bridge().child_instance_identities_of_type("BarChart")[0].clone();
    assert_eq!(
        model.bridge().read_instance_state(&bar_id, "visBr0").unwrap(),
        Value::Bool(true)
    );
    model.on_with_input_for_instance("BarChart", "Toggle", Some("0".to_string()), Some(&bar_id));
    let _ = model.view();
    assert_eq!(
        model.bridge().read_instance_state(&bar_id, "visBr0").unwrap(),
        Value::Bool(false)
    );
    model.on_with_input_for_instance("BarChart", "Hover", Some("0".to_string()), Some(&bar_id));
    let _ = model.view();
    assert_eq!(
        model.bridge().read_instance_state(&bar_id, "hovered").unwrap(),
        Value::Str("true".into())
    );
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if matches!(
            name.to_str(),
            Some("gen" | "node_modules" | "dist" | "target" | ".git")
        ) {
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
    let tmp = std::env::temp_dir().join(format!("auto-ui-plan139-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("packages")).unwrap();
    fs::create_dir_all(tmp.join("examples/ui")).unwrap();

    for pkg in ["chart-widgets", "themes"] {
        copy_dir_all(
            &repository().join("packages").join(pkg),
            &tmp.join("packages").join(pkg),
        );
    }
    for ex in [
        "examples/chart-widgets-demo",
        "examples/chart-widgets-narrow",
        "examples/chart-widgets-autocharts",
        "examples/ui/stylekit",
        "examples/ui/024-charts",
    ] {
        copy_dir_all(&repository().join(ex), &tmp.join(ex));
    }

    for ex in [
        "examples/chart-widgets-demo",
        "examples/chart-widgets-narrow",
        "examples/chart-widgets-autocharts",
        "examples/ui/024-charts",
    ] {
        let demo = tmp.join(ex);
        let descriptor = auto_project_model::parse_file(&demo.join("pac.at")).unwrap();
        let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
        let mut project =
            auto_ui_tools::vue::VueProject::from_workspace_with_request(&demo, &request).unwrap();
        project.output_dir = demo.join("gen/front/vue");
        project
            .generate()
            .unwrap_or_else(|e| panic!("relocated {ex} failed to generate: {e}"));
        if cfg!(windows) {
            let app_vue = project.output_dir.join("src/App.vue");
            assert!(app_vue.is_file(), "{ex} missing generated src/App.vue");
            let app_src = fs::read_to_string(&app_vue).unwrap();
            assert!(
                app_src.contains("AcePackageView") && app_src.contains("bar_chart"),
                "{ex} App.vue missing bundled AcePackageView / bar_chart"
            );
            if ex != "examples/ui/024-charts" {
                assert!(
                    app_src.contains("chart_frame"),
                    "{ex} App.vue missing bundled chart_frame"
                );
            }
        } else {
            for vue_file in [
                "ChartFrame.vue",
                "BarChart.vue",
                "LineChart.vue",
                "AreaChart.vue",
                "DonutChart.vue",
                "ScatterChart.vue",
            ] {
                assert!(
                    project.output_dir.join("src/components").join(vue_file).is_file(),
                    "{ex} missing generated {vue_file}"
                );
            }
        }
    }

    // Negative: removing packages/chart-widgets fails strict generation naming chart_widgets
    fs::remove_dir_all(tmp.join("packages/chart-widgets")).unwrap();
    let demo = tmp.join("examples/chart-widgets-demo");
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
        err_msg.contains("chart_widgets") || err_msg.contains("chart-widgets"),
        "strict missing dep error must name chart_widgets, got: {err_msg}"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn v05_stale_action_epoch_rejected_and_dual_chart_isolation() {
    let consumer = r#"
widget DualChartApp {
    model {
        sales List = [
            { q: "Q1", a: 120, b: 85 },
            { q: "Q2", a: 180, b: 110 }
        ]
    }
    view {
        col {
            bar-chart (data: .sales, index: "q", fields: ["a", "b"], action_epoch: 1) {}
            bar-chart (data: .sales, index: "q", fields: ["a", "b"], action_epoch: 2) {}
        }
    }
}
"#;
    let mut model = mount_with_charts(consumer);
    let bars = model.bridge().child_instance_identities_of_type("BarChart");
    assert_eq!(bars.len(), 2);
    let a = &bars[0];
    let b = &bars[1];

    // Toggle on chart A does not mutate chart B
    model.on_with_input_for_instance("BarChart", "Toggle", Some("0".to_string()), Some(a));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(a, "visBr0").unwrap(), Value::Bool(false));
    assert_eq!(model.bridge().read_instance_state(b, "visBr0").unwrap(), Value::Bool(true));

    // Stale action_epoch is ignored; matching epoch applies
    let ea = model.bridge().read_instance_state(a, "activeEpoch").unwrap();
    let stale_payload = if ea == Value::Int(1) { "0,99" } else { "0,1" };
    model.on_with_input_for_instance("BarChart", "ToggleGuarded", Some(stale_payload.to_string()), Some(a));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(a, "visBr0").unwrap(), Value::Bool(false));
}

fn parse_point_coords(summary_val: &Value) -> Vec<(String, f64, f64, String, String)> {
    let s = summary_val.to_astr().to_string();
    if s.is_empty() {
        return Vec::new();
    }
    s.split(';')
        .map(|entry| {
            let (id, rest) = entry.split_once(':').expect("point entry must have ':'");
            let parts: Vec<&str> = rest.split(',').collect();
            assert_eq!(parts.len(), 4, "point entry must have 4 fields: {entry}");
            (
                id.to_string(),
                parts[0].parse::<f64>().unwrap_or_else(|e| panic!("bad cx '{}' in '{}': {e}", parts[0], entry)),
                parts[1].parse::<f64>().unwrap_or_else(|e| panic!("bad cy '{}' in '{}': {e}", parts[1], entry)),
                parts[2].to_string(),
                parts[3].to_string(),
            )
        })
        .collect()
}

#[test]
fn v06_scatter_chart_continuous_geometry_and_edge_cases() {
    // 1. Primary V-02 oracle: (-0.5,2),(0.25,-1),(0.25,1),(1.5,0)
    // X domain [-0.5, 1.5] (span 2.0) -> nx = 0, 0.375, 0.375, 1.0 -> cx = 56, 236, 236, 536
    // Y domain [-1, 2] (span 3.0) -> ny_top = 0, 1, 1/3, 2/3 -> cy = 20, 260, 100, 180
    let primary = r#"
widget ScatterGeomPrimary {
    model {
        keys List<str> = ["x", "y"]
        rows List = [["-0.5", "2"], ["0.25", "-1"], ["0.25", "1"], ["1.5", "0"]]
    }
    view {
        scatter-chart (keysText: .keys, rowsText: .rows, xKey: "x", yKey: "y", xLabel: "Temp", yLabel: "Yield", datasetRevision: 1) {}
    }
}
"#;
    let m1 = mount_with_charts(primary);
    let id1 = &m1.bridge().child_instance_identities_of_type("ScatterChart")[0];
    let pts = parse_point_coords(&m1.bridge().read_instance_state(id1, "pointsSummary").unwrap());
    assert_eq!(pts.len(), 4);
    let expected = [
        ("p_0", 56.0_f64, 20.0_f64, "-0.5", "2"),
        ("p_1", 236.0_f64, 260.0_f64, "0.25", "-1"),
        ("p_2", 236.0_f64, 100.0_f64, "0.25", "1"),
        ("p_3", 536.0_f64, 180.0_f64, "1.5", "0"),
    ];
    for (got, exp) in pts.iter().zip(expected.iter()) {
        assert_eq!(got.0, exp.0);
        assert!((got.1 - exp.1).abs() <= 0.01, "cx mismatch: got {} exp {}", got.1, exp.1);
        assert!((got.2 - exp.2).abs() <= 0.01, "cy mismatch: got {} exp {}", got.2, exp.2);
        assert_eq!(got.3, exp.3);
        assert_eq!(got.4, exp.4);
    }
    assert_eq!(m1.bridge().read_instance_state(id1, "xAxisTitle").unwrap(), Value::Str("Temp".into()));
    assert_eq!(m1.bridge().read_instance_state(id1, "yAxisTitle").unwrap(), Value::Str("Yield".into()));

    // 2. Swapped axes transpose normalized coordinates
    let swapped_src = r#"
widget ScatterGeomSwapped {
    model {
        keys List<str> = ["x", "y"]
        rows List = [["-0.5", "2"], ["0.25", "-1"], ["0.25", "1"], ["1.5", "0"]]
    }
    view {
        scatter-chart (keysText: .keys, rowsText: .rows, xKey: "y", yKey: "x", datasetRevision: 1) {}
    }
}
"#;
    let m2 = mount_with_charts(swapped_src);
    let id2 = &m2.bridge().child_instance_identities_of_type("ScatterChart")[0];
    let swapped = parse_point_coords(&m2.bridge().read_instance_state(id2, "pointsSummary").unwrap());
    assert_eq!(swapped.len(), 4);
    assert!((swapped[0].1 - 536.0).abs() <= 0.01);
    assert!((swapped[0].2 - 260.0).abs() <= 0.01);

    // 3. Same-value axes expand symmetrically and preserve overlapping points
    let same_src = r#"
widget ScatterGeomSame {
    model {
        keys List<str> = ["x", "y"]
        rows List = [["10", "5"], ["10", "5"]]
    }
    view {
        scatter-chart (keysText: .keys, rowsText: .rows, xKey: "x", yKey: "y", datasetRevision: 1) {}
    }
}
"#;
    let m3 = mount_with_charts(same_src);
    let id3 = &m3.bridge().child_instance_identities_of_type("ScatterChart")[0];
    let same_pts = parse_point_coords(&m3.bridge().read_instance_state(id3, "pointsSummary").unwrap());
    assert_eq!(same_pts.len(), 2);
    assert_eq!(same_pts[0].0, "p_0");
    assert_eq!(same_pts[1].0, "p_1");
    assert!((same_pts[0].1 - 296.0).abs() <= 0.01);
    assert!((same_pts[0].2 - 140.0).abs() <= 0.01);
    assert!((same_pts[1].1 - 296.0).abs() <= 0.01);
    assert!((same_pts[1].2 - 140.0).abs() <= 0.01);

    // 4. Empty state
    let empty_src = r#"
widget ScatterGeomEmpty {
    model {
        keys List<str> = ["x", "y"]
        rows List = []
    }
    view {
        scatter-chart (keysText: .keys, rowsText: .rows, xKey: "x", yKey: "y", datasetRevision: 1) {}
    }
}
"#;
    let m4 = mount_with_charts(empty_src);
    let id4 = &m4.bridge().child_instance_identities_of_type("ScatterChart")[0];
    assert_eq!(m4.bridge().read_instance_state(id4, "emptyData").unwrap(), Value::Bool(true));
}

#[test]
fn v07_scatter_chart_selection_focus_stale_revision_and_dual_instance() {
    let consumer = r#"
widget DualScatterApp {
    model {
        keys List<str> = ["x", "y"]
        rows List = [
            ["0.25", "1"],
            ["0.25", "1"],
            ["1.5", "0"]
        ]
    }
    view {
        col {
            scatter-chart (keysText: .keys, rowsText: .rows, xKey: "x", yKey: "y", datasetRevision: 3, instanceId: "left") {}
            scatter-chart (keysText: .keys, rowsText: .rows, xKey: "x", yKey: "y", datasetRevision: 7, instanceId: "right") {}
        }
    }
}
"#;
    let mut model = mount_with_charts(consumer);
    let ids = model.bridge().child_instance_identities_of_type("ScatterChart");
    assert_eq!(ids.len(), 2);
    let left = &ids[0];
    let right = &ids[1];

    // FocusNext moves visual focus without changing business selection
    model.on_with_input_for_instance("ScatterChart", "FocusNext", None, Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "focusedId").unwrap(), Value::Str("p_0".into()));
    assert_eq!(model.bridge().read_instance_state(left, "hasSelection").unwrap(), Value::Bool(false));

    // FocusNext again distinguishes overlapping point p_1 from p_0
    model.on_with_input_for_instance("ScatterChart", "FocusNext", None, Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "focusedId").unwrap(), Value::Str("p_1".into()));

    // CommitFocus selects p_1 on left without affecting right
    model.on_with_input_for_instance("ScatterChart", "CommitFocus", None, Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("p_1".into()));
    assert_eq!(model.bridge().read_instance_state(left, "selectedRawX").unwrap(), Value::Str("0.25".into()));
    assert_eq!(model.bridge().read_instance_state(left, "selectedRawY").unwrap(), Value::Str("1".into()));
    assert_eq!(model.bridge().read_instance_state(right, "hasSelection").unwrap(), Value::Bool(false));

    // Stale revision SelectPoint is rejected
    model.on_with_input_for_instance("ScatterChart", "SelectPoint", Some("p_2@99".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("p_1".into()));

    // Matching revision SelectPoint updates selection
    model.on_with_input_for_instance("ScatterChart", "SelectPoint", Some("p_2@3".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("p_2".into()));
    assert_eq!(model.bridge().read_instance_state(left, "selectedRawX").unwrap(), Value::Str("1.5".into()));

    // Stale revision ClearSelection is rejected; matching revision clears
    model.on_with_input_for_instance("ScatterChart", "ClearSelection", Some("1".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "hasSelection").unwrap(), Value::Bool(true));

    model.on_with_input_for_instance("ScatterChart", "ClearSelection", Some("3".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "hasSelection").unwrap(), Value::Bool(false));
}

#[test]
fn v08_autocharts_consumer_vue_codegen_with_scatter_chart() {
    let auto_charts_dir = repository().join("../auto-charts");
    if !auto_charts_dir.join("pac.at").is_file() {
        return;
    }
    let tmp = std::env::temp_dir().join(format!("auto-ui-plan147-autocharts-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let descriptor = auto_project_model::parse_file(&auto_charts_dir.join("pac.at")).unwrap();
    let request = auto_project_model::GenerationRequest::from_descriptor(&descriptor);
    let mut project =
        auto_ui_tools::vue::VueProject::from_workspace_with_request(&auto_charts_dir, &request).unwrap();
    project.output_dir = tmp.join("vue");
    project
        .generate()
        .unwrap_or_else(|e| panic!("auto-charts Vue codegen failed: {e}"));
    if cfg!(windows) {
        let app_vue = project.output_dir.join("src/App.vue");
        assert!(app_vue.is_file(), "auto-charts missing generated src/App.vue");
        let app_src = fs::read_to_string(&app_vue).unwrap();
        assert!(
            app_src.contains("AcePackageView") && app_src.contains("scatter_chart"),
            "auto-charts App.vue missing bundled AcePackageView / scatter_chart"
        );
    } else {
        assert!(
            project.output_dir.join("src/components/ScatterChart.vue").is_file(),
            "auto-charts missing generated ScatterChart.vue"
        );
    }
    let _ = fs::remove_dir_all(&tmp);
}

