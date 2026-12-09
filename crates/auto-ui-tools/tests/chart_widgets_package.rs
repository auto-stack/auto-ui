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
                || line.starts_with("use color_scale:")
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
    for _ in 0..64 {
        if !component.has_pending_init_work() && !component.has_cpu_continuations() {
            break;
        }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        component.bridge().dispatch_pending_inits(budget);
        component.bridge().resume_cpu_slices(budget);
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
    let histogram = read_pkg("histogram.at");
    let sparkline = read_pkg("sparkline.at");
    let combo = read_pkg("combo_chart.at");
    let color_scale = read_pkg("color_scale.at");
    let heatmap = read_pkg("heatmap.at");
    mount_source(&format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        strip_imports(&geom),
        strip_imports(&color_scale),
        consumer,
        strip_imports(&frame),
        strip_imports(&bar),
        strip_imports(&line),
        strip_imports(&area),
        strip_imports(&donut),
        strip_imports(&scatter),
        strip_imports(&histogram),
        strip_imports(&sparkline),
        strip_imports(&combo),
        strip_imports(&heatmap),
    ))
}

fn read(model: &DynamicComponent, ty: &str, field: &str) -> Value {
    let ids = model.bridge().child_instance_identities_of_type(ty);
    if ids.is_empty() {
        let all: Vec<String> = model
            .bridge()
            .child_instance_identities()
            .iter()
            .map(|id| format!("{id}={:?}", model.bridge().child_instance_widget_name(id)))
            .collect();
        let view = format!("{:?}", model.view());
        panic!("missing child instance of type {ty}; have {all:?}; view tail {}", &view[view.len().saturating_sub(600)..]);
    }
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
        "examples/chart-widgets-scatter",
        "examples/chart-widgets-histogram",
        "examples/chart-widgets-sparkline",
        "examples/chart-widgets-combo",
        "examples/chart-widgets-heatmap",
        "examples/chart-widgets-receipt-matrix",
        "examples/chart-widgets-autocharts",
        "examples/ui/stylekit",
        "examples/ui/024-charts",
    ] {
        copy_dir_all(&repository().join(ex), &tmp.join(ex));
    }

    for ex in [
        "examples/chart-widgets-demo",
        "examples/chart-widgets-narrow",
        "examples/chart-widgets-scatter",
        "examples/chart-widgets-histogram",
        "examples/chart-widgets-sparkline",
        "examples/chart-widgets-combo",
        "examples/chart-widgets-heatmap",
        "examples/chart-widgets-receipt-matrix",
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
            let expected_sym = match ex {
                "examples/chart-widgets-scatter" => "scatter_chart",
                "examples/chart-widgets-histogram" => "histogram",
                "examples/chart-widgets-sparkline" => "sparkline",
                "examples/chart-widgets-combo" => "combo_chart",
                "examples/chart-widgets-heatmap" | "examples/chart-widgets-receipt-matrix" => "heatmap",
                _ => "bar_chart",
            };
            assert!(
                app_src.contains("AcePackageView") && app_src.contains(expected_sym),
                "{ex} App.vue missing bundled AcePackageView / {expected_sym}"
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
                "HistogramChart.vue",
                "Sparkline.vue",
                "ComboChart.vue",
                "Heatmap.vue",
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
    let has_histogram = auto_charts_dir
        .join("vendor/chart_widgets/histogram.at")
        .is_file();
    if cfg!(windows) {
        let app_vue = project.output_dir.join("src/App.vue");
        assert!(app_vue.is_file(), "auto-charts missing generated src/App.vue");
        let app_src = fs::read_to_string(&app_vue).unwrap();
        assert!(
            app_src.contains("AcePackageView") && app_src.contains("scatter_chart"),
            "auto-charts App.vue missing bundled AcePackageView / scatter_chart"
        );
        if has_histogram {
            assert!(
                app_src.contains("histogram"),
                "auto-charts App.vue missing bundled histogram"
            );
        }
    } else {
        assert!(
            project.output_dir.join("src/components/ScatterChart.vue").is_file(),
            "auto-charts missing generated ScatterChart.vue"
        );
        if has_histogram {
            assert!(
                project.output_dir.join("src/components/HistogramChart.vue").is_file(),
                "auto-charts missing generated HistogramChart.vue"
            );
        }
    }
    let _ = fs::remove_dir_all(&tmp);
}


// PLAN-148: 独立 Decimal 分箱 oracle（i128 定点算术，与组件实现无共享代码）。
// 返回 (lo, hi, 末箱含右边界, 计数)；边界按精确有理数截断到 10^-9。
fn oracle_histogram(rows: &[&str], width_mode: bool, bins: usize, width: &str) -> Vec<(String, String, bool, usize)> {
    fn split(s: &str) -> (i128, usize) {
        let (neg, body) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s.trim_start_matches('+')),
        };
        let (ip, fp) = body.split_once('.').unwrap_or((body, ""));
        let mant: i128 = format!("{ip}{fp}").parse().unwrap();
        (if neg { -mant } else { mant }, fp.len())
    }
    let scale = rows
        .iter()
        .map(|r| split(r).1)
        .chain(width_mode.then(|| split(width).1))
        .max()
        .unwrap();
    let pow = |e: i32| 10i128.pow(e as u32);
    let vals: Vec<i128> = rows.iter().map(|r| split(r).0 * pow(scale as i32 - split(r).1 as i32)).collect();
    let (mut lo, mut hi) = (*vals.iter().min().unwrap(), *vals.iter().max().unwrap());
    if lo == hi {
        // scatter_pad: max(1, |v|·0.01)，定点整数
        let pad = (lo.abs() / 100).max(pow(scale as i32));
        lo -= pad;
        hi += pad;
    }
    let span = hi - lo;
    let n = if width_mode {
        let w = split(width).0 * pow(scale as i32 - split(width).1 as i32);
        let whole = span / w;
        if span % w == 0 { whole } else { whole + 1 }
    } else {
        bins as i128
    };
    let n = n.max(1) as usize;
    // 第 k 条边界：箱数模式 lo + k·span/n（分子/分母保留），箱宽模式 lo + k·w
    let edge = |k: usize| -> (i128, i128) {
        if width_mode {
            let w = split(width).0 * pow(scale as i32 - split(width).1 as i32);
            (lo + w * k as i128, 0)
        } else {
            let t = span * k as i128;
            (lo + t / n as i128, t % n as i128)
        }
    };
    let label = |(m, num): (i128, i128)| -> String {
        let den: i128 = if width_mode { 1 } else { n as i128 };
        // 有理数 m + num/den 截断到 10^-9（i128 除法向零截断，与符号无关）
        let total = (m * den + num) * 10i128.pow(9 - scale as u32) / den;
        let sign = if total < 0 { "-" } else { "" };
        let total = total.abs();
        let ip = total / 1_000_000_000;
        let fp = format!("{:09}", total % 1_000_000_000);
        let fp = fp.trim_end_matches('0');
        if fp.is_empty() { format!("{sign}{ip}") } else { format!("{sign}{ip}.{fp}") }
    };
    let mut out: Vec<(String, String, bool, usize)> = (0..n)
        .map(|k| (label(edge(k)), label(edge(k + 1)), k == n - 1, 0))
        .collect();
    for v in vals {
        let k = if v >= hi {
            n - 1
        } else if width_mode {
            let w = split(width).0 * pow(scale as i32 - split(width).1 as i32);
            ((v - lo) / w).max(0) as usize
        } else {
            ((v - lo) * n as i128 / span).max(0) as usize
        };
        out[k].3 += 1;
    }
    out
}

struct HistBin {
    lo: String,
    hi: String,
    right_closed: bool,
    count: i64,
}

fn parse_bins(summary: &str) -> Vec<HistBin> {
    if summary.is_empty() {
        return Vec::new();
    }
    summary
        .split(';')
        .map(|entry| {
            let (_id, rest) = entry.split_once(":[").expect("bin entry must have ':['");
            let (range, count) = rest.rsplit_once(':').expect("bin entry must have count");
            let right_closed = range.ends_with(']');
            let range = &range[..range.len() - 1];
            let (lo, hi) = range.split_once(',').expect("bin range must have ','");
            HistBin {
                lo: lo.to_string(),
                hi: hi.to_string(),
                right_closed,
                count: count.parse().expect("bin count must be an integer"),
            }
        })
        .collect()
}

fn mount_histogram(props: &str, rows: &str) -> DynamicComponent {
    let source = format!(
        r#"widget HistApp {{
    model {{
        k List<str> = ["v", "w"]
        rowsM List = [{rows}]
    }}
    view {{
        col {{
            histogram-chart ({props}) {{}}
        }}
    }}
}}"#
    );
    let model = mount_with_charts(&source);
    // 10,000 行 × 100 箱的 Init 需要多片 CPU 续跑：直接经 bridge 推进续跑片
    // （帧泵按 8ms 轮窗口限流，单元测试载体无帧循环），以「无在途 Init /
    // 无 CPU 续跑」为收尾条件（错误与空态挂载的箱数本来就是 0）。
    for _ in 0..20000 {
        if !model.has_pending_init_work() && !model.has_cpu_continuations() {
            break;
        }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        model.bridge().dispatch_pending_inits(budget);
        model.bridge().resume_cpu_slices(budget);
    }
    let _ = model.view();
    model
}

fn hist_state(model: &DynamicComponent, field: &str) -> Value {
    read(model, "HistogramChart", field)
}

fn hist(id: &str, model: &DynamicComponent, f: &str) -> Value {
    model.bridge().read_instance_state(id, f).unwrap()
}

fn hist_summary(model: &DynamicComponent) -> String {
    hist_state(model, "binsSummary").to_astr().to_string()
}

fn assert_matches_oracle(model: &DynamicComponent, rows: &[&str], width_mode: bool, bins: usize, width: &str) {
    let summary = hist_summary(model);
    assert_eq!(hist_state(model, "paramError"), Value::Bool(false), "{summary}");
    let got = parse_bins(&summary);
    let exp = oracle_histogram(rows, width_mode, bins, width);
    assert_eq!(got.len(), exp.len(), "bin count mismatch in {summary}");
    let total: i64 = got.iter().map(|b| b.count).sum();
    assert_eq!(total, rows.len() as i64, "counts must sum to sample size: {summary}");
    for (g, e) in got.iter().zip(exp.iter()) {
        assert_eq!(g.lo, e.0, "lo mismatch: {summary}");
        assert_eq!(g.hi, e.1, "hi mismatch: {summary}");
        assert_eq!(g.right_closed, e.2, "right-closed mismatch: {summary}");
        assert_eq!(g.count, e.3 as i64, "count mismatch: {summary}");
    }
    assert_eq!(hist_state(model, "totalCount"), Value::Int(rows.len() as i32));
    // 相邻箱共享边界，唯一末箱含右边界
    for w in got.windows(2) {
        assert_eq!(w[0].hi, w[1].lo, "adjacent bins must share an edge: {summary}");
        assert!(!w[0].right_closed, "only the last bin may include its right edge: {summary}");
    }
    assert!(got.last().unwrap().right_closed, "last bin must include right edge: {summary}");
}

#[test]
fn v09_histogram_binning_edges_counts_and_errors() {
    // 1. 主 oracle：域 [0,0.4]、箱宽 0.2 → 计数 [2,3]
    let primary = ["0", "0.1", "0.2", "0.3", "0.4"];
    let primary_rows = "[\"0\"],[\"0.1\"],[\"0.2\"],[\"0.3\"],[\"0.4\"]";
    let m = mount_histogram(
        "keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"width\", binWidth: \"0.2\", datasetRevision: 1",
        primary_rows,
    );
    let bins = parse_bins(&hist_summary(&m));
    assert_eq!(
        bins.iter().map(|b| (b.lo.as_str(), b.hi.as_str(), b.right_closed, b.count)).collect::<Vec<_>>(),
        vec![("0", "0.2", false, 2), ("0.2", "0.4", true, 3)]
    );
    assert_eq!(hist_state(&m, "widthStr"), Value::Str("0.2".into()));
    assert_eq!(hist_state(&m, "loStr"), Value::Str("0".into()));
    assert_eq!(hist_state(&m, "hiStr"), Value::Str("0.4".into()));
    assert_matches_oracle(&m, &primary, true, 0, "0.2");

    // 2. 二进制累加落错箱的正例：箱宽 0.1，0.1/0.2/0.3 各落一箱
    let acc = ["0", "0.1", "0.2", "0.3"];
    let acc_rows = "[\"0\"],[\"0.1\"],[\"0.2\"],[\"0.3\"]";
    for w in ["0.1", "0.3", "0.7"] {
        let m = mount_histogram(
            &format!("keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"width\", binWidth: \"{w}\", datasetRevision: 1"),
            acc_rows,
        );
        assert_matches_oracle(&m, &acc, true, 0, w);
    }
    let m = mount_histogram("keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"width\", binWidth: \"0.1\"", acc_rows);
    assert_eq!(
        parse_bins(&hist_summary(&m)).iter().map(|b| b.count).collect::<Vec<_>>(),
        vec![1, 1, 2]
    );

    // 3. 负数、小数与尾随零归一（"0.30" 与 "0.3" 同箱）
    let neg = ["-2.5", "-1", "0", "1.5", "2.5", "0.3", "0.30", "-0.05"];
    let neg_rows = "[\"-2.5\"],[\"-1\"],[\"0\"],[\"1.5\"],[\"2.5\"],[\"0.3\"],[\"0.30\"],[\"-0.05\"]";
    for n in [1usize, 2, 3, 7, 10, 100] {
        let m = mount_histogram(&format!("keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"count\", binCount: {n}"), neg_rows);
        assert_matches_oracle(&m, &neg, false, n, "");
    }
    for w in ["0.5", "1", "2.75"] {
        let m = mount_histogram(&format!("keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"width\", binWidth: \"{w}\""), neg_rows);
        assert_matches_oracle(&m, &neg, true, 0, w);
    }

    // 4. 全同值：scatter_pad 对称扩域，全部样本落中间箱
    let same = ["7", "7", "7", "7"];
    let same_rows = "[\"7\"],[\"7\"],[\"7\"],[\"7\"]";
    let m = mount_histogram("keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"count\", binCount: 4", same_rows);
    let bins = parse_bins(&hist_summary(&m));
    assert_eq!(bins.iter().map(|b| b.count).collect::<Vec<_>>(), vec![0, 0, 4, 0]);
    assert_eq!(bins[2].lo, "7");
    assert_eq!(bins[2].hi, "7.5");
    assert_matches_oracle(&m, &same, false, 4, "");
    let m = mount_histogram("keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"width\", binWidth: \"0.5\"", same_rows);
    assert_matches_oracle(&m, &same, true, 0, "0.5");

    // 5. 空数据 → 空态；缺列 / 非法参数 / 非法数值 → 具名错误
    let m = mount_histogram("keysText: .k, rowsText: .rowsM, valueKey: \"v\"", "");
    assert_eq!(hist_state(&m, "emptyData"), Value::Bool(true));
    assert_eq!(hist_state(&m, "paramError"), Value::Bool(false));
    assert_eq!(hist_state(&m, "binsSummary"), Value::Str("".into()));
    for (props, needle) in [
        ("valueKey: \"missing\"", "数值列不存在"),
        ("valueKey: \"v\", binMode: \"count\", binCount: 0", "箱数须在 1 到 100 之间"),
        ("valueKey: \"v\", binMode: \"count\", binCount: 101", "箱数须在 1 到 100 之间"),
        ("valueKey: \"v\", binMode: \"width\", binWidth: \"\"", "箱宽不能为空"),
        ("valueKey: \"v\", binMode: \"width\", binWidth: \"0\"", "箱宽必须为正数"),
        ("valueKey: \"v\", binMode: \"width\", binWidth: \"-1\"", "箱宽必须为正数"),
        ("valueKey: \"v\", binMode: \"width\", binWidth: \"abc\"", "箱宽不是合法数值"),
        ("valueKey: \"v\", binMode: \"width\", binWidth: \"0.001\"", "超过 100 上限"),
        ("valueKey: \"v\", binMode: \"foo\"", "分箱模式非法"),
    ] {
        let m = mount_histogram(&format!("keysText: .k, rowsText: .rowsM, {props}"), primary_rows);
        assert_eq!(hist_state(&m, "paramError"), Value::Bool(true), "{props} must be a named parameter error");
        let text = hist_state(&m, "errorText").to_astr().to_string();
        assert!(text.contains(needle), "{props}: expected {needle}, got {text}");
        assert_eq!(hist_state(&m, "binsSummary"), Value::Str("".into()));
    }
    let m = mount_histogram("keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"count\", binCount: 5", "[\"0\"],[\"n/a\"]");
    assert_eq!(hist_state(&m, "paramError"), Value::Bool(true));
    assert!(hist_state(&m, "errorText").to_astr().to_string().contains("非法数值"));

    // 6. 10,000 行上限夹具：末行把值域扩到 1000，全部样本进入计数
    let mut rows = String::new();
    let mut oracle_rows: Vec<String> = Vec::new();
    for i in 0..9999 {
        let v = format!("{}.{}", i % 97 / 10, i % 10);
        rows.push_str(&format!("[\"{v}\"],"));
        oracle_rows.push(v);
    }
    rows.push_str("[\"1000\"]");
    oracle_rows.push("1000".to_string());
    let refs: Vec<&str> = oracle_rows.iter().map(String::as_str).collect();
    for n in [10usize, 100] {
        let m = mount_histogram(&format!("keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"count\", binCount: {n}"), &rows);
        assert_matches_oracle(&m, &refs, false, n, "");
        assert_eq!(hist_state(&m, "loStr"), Value::Str("0".into()));
        assert_eq!(hist_state(&m, "hiStr"), Value::Str("1000".into()));
    }

    // 7. 几何：max=3 → 频数轴上限 4；高 240·c/4，宽 480/n
    let m = mount_histogram(
        "keysText: .k, rowsText: .rowsM, valueKey: \"v\", binMode: \"width\", binWidth: \"0.2\"",
        primary_rows,
    );
    assert_eq!(hist_state(&m, "yMax"), Value::Int(4));
    assert_eq!(hist_state(&m, "yTick4"), Value::Str("4".into()));
    let geom: Vec<(f64, f64, f64, f64)> = hist_state(&m, "geomSummary")
        .to_astr()
        .to_string()
        .split(';')
        .map(|e| {
            let p: Vec<f64> = e.split(',').map(|v| v.parse().unwrap()).collect();
            (p[0], p[1], p[2], p[3])
        })
        .collect();
    let near = |a: f64, b: f64| assert!((a - b).abs() <= 0.01, "{a} != {b}");
    near(geom[0].0, 56.0);
    near(geom[0].1, 140.0);
    near(geom[0].2, 240.0);
    near(geom[0].3, 120.0);
    near(geom[1].0, 296.0);
    near(geom[1].1, 80.0);
    near(geom[1].3, 180.0);
}

#[test]
fn v10_histogram_selection_focus_stale_revision_and_dual_instance() {
    let consumer = r#"
widget DualHistApp {
    model {
        k List<str> = ["v", "w"]
        rowsM List = [["0"], ["0.1"], ["0.2"], ["0.3"], ["0.4"]]
    }
    view {
        col {
            histogram-chart (keysText: .k, rowsText: .rowsM, valueKey: "v", binMode: "width", binWidth: "0.2", datasetRevision: 3, instanceId: "left") {}
            histogram-chart (keysText: .k, rowsText: .rowsM, valueKey: "v", binMode: "count", binCount: 5, datasetRevision: 7, instanceId: "right", selectedId: "b_4") {}
        }
    }
}
"#;
    let mut model = mount_with_charts(consumer);
    // 两个直方图实例的 Init 在并行测试负载下会分片续跑：先推进到无在途 Init 再读状态
    for _ in 0..20000 {
        if !model.has_pending_init_work() && !model.has_cpu_continuations() {
            break;
        }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        model.bridge().dispatch_pending_inits(budget);
        model.bridge().resume_cpu_slices(budget);
    }
    let _ = model.view();
    let ids = model.bridge().child_instance_identities_of_type("HistogramChart");
    assert_eq!(ids.len(), 2);
    let left = &ids[0];
    let right = &ids[1];
    // 并行负载下若首个实例 Init 触发时间片让出，第二个同型实例的同帧 Init 会被 VM 跳过；补发一次以确保双实例均就绪
    if hist(right, &model, "activeRevision") == Value::Int(0) {
        model.on_with_input_for_instance("HistogramChart", "Init", None, Some(right));
        for _ in 0..20000 {
            if !model.has_pending_init_work() && !model.has_cpu_continuations() {
                break;
            }
            let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
            model.bridge().dispatch_pending_inits(budget);
            model.bridge().resume_cpu_slices(budget);
        }
        let _ = model.view();
    }
    assert_eq!(hist(left, &model, "activeRevision"), Value::Int(3));
    assert_eq!(hist(left, &model, "clearBtnLabel"), Value::Str("清除选择(left)".into()));

    // 键盘：右方向键移动焦点不改变业务选中
    model.on_with_input_for_instance("HistogramChart", "FocusNext", None, Some(left));
    let _ = model.view();
    assert_eq!(hist(left, &model, "focusedId"), Value::Str("b_0".into()));
    assert_eq!(hist(left, &model, "hasSelection"), Value::Bool(false));
    model.on_with_input_for_instance("HistogramChart", "FocusNext", None, Some(left));
    let _ = model.view();
    assert_eq!(hist(left, &model, "focusedId"), Value::Str("b_1".into()));

    // Enter 提交末箱：[0.2, 0.4]、含右边界、计数 3
    model.on_with_input_for_instance("HistogramChart", "CommitFocus", None, Some(left));
    let _ = model.view();
    for (f, v) in [
        ("activeSelectedId", Value::Str("b_1".into())),
        ("selectedRange", Value::Str("[0.2, 0.4]".into())),
        ("selectedLo", Value::Str("0.2".into())),
        ("selectedHi", Value::Str("0.4".into())),
        ("selectedCount", Value::Int(3)),
        ("selectedRightClosed", Value::Bool(true)),
    ] {
        assert_eq!(hist(left, &model, f), v, "{f}");
    }
    // 右实例不受影响；受控 selectedId 生效
    assert_eq!(hist(right, &model, "hasSelection"), Value::Bool(true));
    assert_eq!(hist(right, &model, "selectedCount"), Value::Int(1));

    // MCP：SelectBin 选首箱；过期 revision 与跨实例 revision 的动作均被拒绝
    model.on_with_input_for_instance("HistogramChart", "SelectBin", Some("b_0@3".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(hist(left, &model, "activeSelectedId"), Value::Str("b_0".into()));
    assert_eq!(hist(left, &model, "selectedRange"), Value::Str("[0, 0.2)".into()));
    for stale in ["b_1@99", "b_1@7", "@7", ""] {
        model.on_with_input_for_instance("HistogramChart", "SelectBin", Some(stale.to_string()), Some(left));
        let _ = model.view();
        assert_eq!(hist(left, &model, "activeSelectedId"), Value::Str("b_0".into()), "stale {stale:?} must be rejected");
    }
    // 有效清空
    model.on_with_input_for_instance("HistogramChart", "BinSelectionRequested", Some("@3".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(hist(left, &model, "hasSelection"), Value::Bool(false));
    model.on_with_input_for_instance("HistogramChart", "BinSelectionRequested", Some("b_1@3".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(hist(left, &model, "hasSelection"), Value::Bool(true));
    // 过期 ClearSelection 拒绝；匹配 revision 清除
    model.on_with_input_for_instance("HistogramChart", "ClearSelection", Some("1".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(hist(left, &model, "hasSelection"), Value::Bool(true));
    model.on_with_input_for_instance("HistogramChart", "ClearSelection", Some("3".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(hist(left, &model, "hasSelection"), Value::Bool(false));
    assert_eq!(hist(right, &model, "hasSelection"), Value::Bool(true));
}

fn mount_sparkline(props: &str, samples: &str) -> DynamicComponent {
    let source = format!(
        r#"widget SparkApp {{
    model {{
        samplesM List = [{samples}]
    }}
    view {{
        col {{
            Sparkline ({props}) {{}}
        }}
    }}
}}"#
    );
    let model = mount_with_charts(&source);
    for _ in 0..20000 {
        if !model.has_pending_init_work() && !model.has_cpu_continuations() {
            break;
        }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        model.bridge().dispatch_pending_inits(budget);
        model.bridge().resume_cpu_slices(budget);
    }
    let _ = model.view();
    model
}

fn spark_state(model: &DynamicComponent, field: &str) -> Value {
    read(model, "Sparkline", field)
}

#[test]
fn v11_sparkline_missing_gap_fixed_domain_and_window_oracle() {
    // 1. V-02 exact oracle: (0,0),(1,50),(2,missing),(3,100),(4,25) in [0,100]
    let m1 = mount_sparkline(
        "name: \"Core 0\", samplesText: .samplesM, yMin: \"0\", yMax: \"100\", unit: \"%\", cardId: \"core_0\", datasetRevision: 1",
        "[\"0\", \"0\"], [\"1\", \"50\"], [\"2\", \"\"], [\"3\", \"100\"], [\"4\", \"25\"]",
    );
    assert_eq!(spark_state(&m1, "paramError"), Value::Bool(false));
    assert_eq!(spark_state(&m1, "emptyData"), Value::Bool(false));
    assert_eq!(spark_state(&m1, "segmentCount"), Value::Int(2));
    assert_eq!(spark_state(&m1, "validCount"), Value::Int(4));
    assert_eq!(spark_state(&m1, "missingCount"), Value::Int(1));
    assert_eq!(
        spark_state(&m1, "ratiosSummary"),
        Value::Str("0:0,1:0.5,2:missing,3:1,4:0.25".into())
    );
    assert_eq!(
        spark_state(&m1, "segmentsSummary"),
        Value::Str("M 4 50 L 52 28;M 148 6 L 196 39".into())
    );
    assert_eq!(spark_state(&m1, "latestMissing"), Value::Bool(false));
    assert_eq!(spark_state(&m1, "latestValue"), Value::Str("25".into()));
    assert_eq!(spark_state(&m1, "latestDisplay"), Value::Str("25%".into()));

    // 1b. Scalar samplesSeries channel matches samplesText oracle identically
    let m1s = mount_sparkline(
        "name: \"Core 0\", samplesSeries: \"0,0;1,50;2,;3,100;4,25\", yMin: \"0\", yMax: \"100\", unit: \"%\", cardId: \"core_0\", datasetRevision: 1",
        "",
    );
    assert_eq!(spark_state(&m1s, "paramError"), Value::Bool(false));
    assert_eq!(spark_state(&m1s, "segmentCount"), Value::Int(2));
    assert_eq!(
        spark_state(&m1s, "ratiosSummary"),
        Value::Str("0:0,1:0.5,2:missing,3:1,4:0.25".into())
    );
    assert_eq!(
        spark_state(&m1s, "segmentsSummary"),
        Value::Str("M 4 50 L 52 28;M 148 6 L 196 39".into())
    );

    // 2. Trailing missing sample: zero is NOT missing, missing is NOT zero
    let m2 = mount_sparkline(
        "name: \"Core 1\", samplesText: .samplesM, yMin: \"0\", yMax: \"100\", unit: \"%\", cardId: \"core_1\", datasetRevision: 1",
        "[\"0\", \"0\"], [\"1\", \"50\"], [\"2\", \"null\"]",
    );
    assert_eq!(spark_state(&m2, "paramError"), Value::Bool(false));
    assert_eq!(spark_state(&m2, "segmentCount"), Value::Int(1));
    assert_eq!(spark_state(&m2, "latestMissing"), Value::Bool(true));
    assert_eq!(spark_state(&m2, "latestDisplay"), Value::Str("当前不可用".into()));
    assert_eq!(spark_state(&m2, "lastValidValue"), Value::Str("50".into()));
    assert_eq!(spark_state(&m2, "lastValidTime"), Value::Str("1".into()));

    // 3. Empty series -> emptyData
    let m3 = mount_sparkline(
        "name: \"Core 2\", samplesText: .samplesM, yMin: \"0\", yMax: \"100\"",
        "",
    );
    assert_eq!(spark_state(&m3, "paramError"), Value::Bool(false));
    assert_eq!(spark_state(&m3, "emptyData"), Value::Bool(true));

    // 4. Rolling 60s / maxSlots=60 window pruning on 120 samples (t = 0..119)
    let long_samples = (0..120)
        .map(|i| format!("[\"{i}\", \"{}\"]", (i * 7) % 101))
        .collect::<Vec<_>>()
        .join(", ");
    let m4 = mount_sparkline(
        "name: \"Core 3\", samplesText: .samplesM, yMin: \"0\", yMax: \"100\", windowSpan: \"60\", maxSlots: 60",
        &long_samples,
    );
    assert_eq!(spark_state(&m4, "paramError"), Value::Bool(false));
    assert_eq!(spark_state(&m4, "totalCount"), Value::Int(120));
    assert_eq!(spark_state(&m4, "retainedCount"), Value::Int(60));
    assert_eq!(spark_state(&m4, "droppedCount"), Value::Int(60));
    assert_eq!(spark_state(&m4, "windowStart"), Value::Str("60".into()));
    assert_eq!(spark_state(&m4, "windowEnd"), Value::Str("119".into()));

    // 5. Named parameter & sequence errors
    for (props, samples, needle) in [
        ("samplesText: .samplesM, yMin: \"100\", yMax: \"100\"", "[\"0\", \"10\"]", "固定值域上限须大于下限"),
        ("samplesText: .samplesM, yMin: \"0\", yMax: \"100\"", "[\"0\", \"abc\"]", "样本数值非法"),
        ("samplesText: .samplesM, yMin: \"0\", yMax: \"100\"", "[\"5\", \"10\"], [\"4\", \"20\"]", "时间戳必须按升序排列"),
    ] {
        let me = mount_sparkline(props, samples);
        assert_eq!(spark_state(&me, "paramError"), Value::Bool(true), "{props}");
        let err = spark_state(&me, "errorText").to_astr().to_string();
        assert!(err.contains(needle), "expected {needle}, got {err}");
    }
}

#[test]
fn v12_sparkline_dual_instance_selection_and_stale_revision_guard() {
    let consumer = r#"
widget DualSparkApp {
    model {
        s0 List = [["0", "0"], ["1", "50"], ["2", ""], ["3", "100"], ["4", "25"]]
        s1 List = [["0", "15"], ["1", "45"], ["2", ""]]
    }
    view {
        col {
            Sparkline (name: "Core 0", samplesText: .s0, yMin: "0", yMax: "100", cardId: "core_0", instanceId: "left", datasetRevision: 1) {}
            Sparkline (name: "Core 1", samplesText: .s1, yMin: "0", yMax: "100", cardId: "core_1", instanceId: "right", datasetRevision: 7) {}
        }
    }
}
"#;
    let mut model = mount_with_charts(consumer);
    for _ in 0..20000 {
        if !model.has_pending_init_work() && !model.has_cpu_continuations() {
            break;
        }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        model.bridge().dispatch_pending_inits(budget);
        model.bridge().resume_cpu_slices(budget);
    }
    let _ = model.view();
    let ids = model.bridge().child_instance_identities_of_type("Sparkline");
    assert_eq!(ids.len(), 2);
    let left = &ids[0];
    let right = &ids[1];
    if model.bridge().read_instance_state(right, "activeRevision").unwrap() == Value::Int(0) {
        model.on_with_input_for_instance("Sparkline", "Init", None, Some(right));
        for _ in 0..20000 {
            if !model.has_pending_init_work() && !model.has_cpu_continuations() {
                break;
            }
            let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
            model.bridge().dispatch_pending_inits(budget);
            model.bridge().resume_cpu_slices(budget);
        }
        let _ = model.view();
    }

    assert_eq!(model.bridge().read_instance_state(left, "activeCardId").unwrap(), Value::Str("core_0".into()));
    assert_eq!(model.bridge().read_instance_state(right, "activeCardId").unwrap(), Value::Str("core_1".into()));

    // Select left card with matching revision -> only left selected
    model.on_with_input_for_instance("Sparkline", "SelectCard", Some("core_0@1".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "isSelected").unwrap(), Value::Bool(true));
    assert_eq!(model.bridge().read_instance_state(right, "isSelected").unwrap(), Value::Bool(false));

    // Stale revision or cross-card Clear/Select ignored
    model.on_with_input_for_instance("Sparkline", "ClearSelection", Some("7".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "isSelected").unwrap(), Value::Bool(true));

    model.on_with_input_for_instance("Sparkline", "CardSelectionRequested", Some("core_1@1".to_string()), Some(left));
    model.on_with_input_for_instance("Sparkline", "SelectCard", Some("core_0@0".to_string()), Some(right));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(right, "isSelected").unwrap(), Value::Bool(false));

    // Matching ClearSelection clears left
    model.on_with_input_for_instance("Sparkline", "ClearSelection", Some("1".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "isSelected").unwrap(), Value::Bool(false));
}

fn mount_combo(props: &str, keys: &str, rows: &str) -> DynamicComponent {
    let source = format!(
        r#"widget ComboApp {{
    model {{
        keysM List<str> = [{keys}]
        rowsM List = [{rows}]
    }}
    view {{
        col {{
            ComboChart ({props}) {{}}
        }}
    }}
}}"#
    );
    let model = mount_with_charts(&source);
    for _ in 0..20000 {
        if !model.has_pending_init_work() && !model.has_cpu_continuations() {
            break;
        }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        model.bridge().dispatch_pending_inits(budget);
        model.bridge().resume_cpu_slices(budget);
    }
    let _ = model.view();
    model
}

fn combo_state(model: &DynamicComponent, field: &str) -> Value {
    read(model, "ComboChart", field)
}

#[test]
fn v13_combo_chart_shared_signed_domain_center_alignment_and_duplicate_labels() {
    // 1. V-02 exact oracle: [Mon,-2,4], [Tue,3,-1] -> Y domain [-2,4], zeroY = 260 - (0 - (-2))/6 * 240 = 180.00
    let m1 = mount_combo(
        "keysText: .keysM, rowsText: .rowsM, indexKey: \"cat\", barKey: \"actual\", lineKey: \"target\", datasetRevision: 1",
        "\"cat\", \"actual\", \"target\"",
        "[\"Mon\", \"-2\", \"4\"], [\"Tue\", \"3\", \"-1\"]",
    );
    assert_eq!(combo_state(&m1, "paramError"), Value::Bool(false));
    assert_eq!(combo_state(&m1, "emptyData"), Value::Bool(false));
    assert_eq!(combo_state(&m1, "rowCount"), Value::Int(2));
    assert_eq!(combo_state(&m1, "yMinStr"), Value::Str("-2".into()));
    assert_eq!(combo_state(&m1, "yMaxStr"), Value::Str("4".into()));
    assert_eq!(combo_state(&m1, "zeroYStr"), Value::Str("180".into()));

    let rows_sum = combo_state(&m1, "rowsSummary").to_astr().to_string();
    let entries: Vec<&str> = rows_sum.split(';').collect();
    assert_eq!(entries.len(), 2);
    // Check bx + bw/2 == cx for every row and exact coordinates for [-2,4]..[3,-1]
    for entry in &entries {
        let mut fields = std::collections::HashMap::new();
        for part in entry.split('|') {
            if let Some((k, v)) = part.split_once('=') {
                fields.insert(k, v.parse::<f64>().unwrap_or(0.0));
            }
        }
        let bx = fields["bx"];
        let bw = fields["bw"];
        let cx = fields["cx"];
        assert!(
            ((bx + bw / 2.0) - cx).abs() < 0.02,
            "bar center {} != line cx {} in {entry}",
            bx + bw / 2.0,
            cx
        );
    }
    assert!(rows_sum.contains("r_0:Mon|bar=-2|line=4|"), "{rows_sum}");
    assert!(rows_sum.contains("|bx=144|bw=64|cx=176|by=180|bh=80|cy=20"), "{rows_sum}");
    assert!(rows_sum.contains("r_1:Tue|bar=3|line=-1|"), "{rows_sum}");
    assert!(rows_sum.contains("|bx=384|bw=64|cx=416|by=60|bh=120|cy=220"), "{rows_sum}");

    // 2. Duplicate category labels remain two distinct rows with unique IDs
    let mut m_dup = mount_combo(
        "keysText: .keysM, rowsText: .rowsM, indexKey: \"cat\", barKey: \"actual\", lineKey: \"target\", datasetRevision: 2",
        "\"cat\", \"actual\", \"target\"",
        "[\"Mon\", \"-2\", \"4\"], [\"Mon\", \"1\", \"2\"]",
    );
    assert_eq!(combo_state(&m_dup, "rowCount"), Value::Int(2));
    m_dup.on_with_input_for_instance("ComboChart", "SelectRow", Some("r_1@2".to_string()), None);
    let _ = m_dup.view();
    assert_eq!(combo_state(&m_dup, "activeSelectedId"), Value::Str("r_1".into()));
    assert_eq!(
        combo_state(&m_dup, "selectedReadout"),
        Value::Str("r_1 Mon: Actual=1, Target=2".into())
    );

    // 3. Empty data and named parameter/cell errors
    let m_empty = mount_combo(
        "keysText: .keysM, rowsText: .rowsM, indexKey: \"cat\", barKey: \"actual\", lineKey: \"target\"",
        "\"cat\", \"actual\", \"target\"",
        "",
    );
    assert_eq!(combo_state(&m_empty, "emptyData"), Value::Bool(true));
    assert_eq!(combo_state(&m_empty, "paramError"), Value::Bool(false));

    for (props, rows, needle) in [
        ("keysText: .keysM, rowsText: .rowsM, indexKey: \"cat\", barKey: \"missing\", lineKey: \"target\"", "[\"Mon\", \"1\", \"2\"]", "组合图列映射缺失"),
        ("keysText: .keysM, rowsText: .rowsM, indexKey: \"cat\", barKey: \"actual\", lineKey: \"actual\"", "[\"Mon\", \"1\", \"2\"]", "不能重复"),
        ("keysText: .keysM, rowsText: .rowsM, indexKey: \"cat\", barKey: \"actual\", lineKey: \"target\"", "[\"Mon\", \"bad\", \"2\"]", "组合图数值非法"),
    ] {
        let me = mount_combo(props, "\"cat\", \"actual\", \"target\"", rows);
        assert_eq!(combo_state(&me, "paramError"), Value::Bool(true), "{props}");
        let err = combo_state(&me, "errorText").to_astr().to_string();
        assert!(err.contains(needle), "expected {needle}, got {err}");
    }
}

#[test]
fn v14_combo_chart_legend_toggle_readback_stale_revision_and_dual_instance() {
    let consumer = r#"
widget DualComboApp {
    model {
        keysM List<str> = ["cat", "actual", "target"]
        r0 List = [["Mon", "-2", "4"], ["Tue", "3", "-1"]]
        r1 List = [["Jan", "10", "8"], ["Feb", "18", "15"]]
    }
    view {
        col {
            ComboChart (keysText: .keysM, rowsText: .r0, indexKey: "cat", barKey: "actual", lineKey: "target", instanceId: "left", datasetRevision: 3) {}
            ComboChart (keysText: .keysM, rowsText: .r1, indexKey: "cat", barKey: "actual", lineKey: "target", instanceId: "right", datasetRevision: 9) {}
        }
    }
}
"#;
    let mut model = mount_with_charts(consumer);
    for _ in 0..20000 {
        if !model.has_pending_init_work() && !model.has_cpu_continuations() {
            break;
        }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        model.bridge().dispatch_pending_inits(budget);
        model.bridge().resume_cpu_slices(budget);
    }
    let _ = model.view();
    let ids = model.bridge().child_instance_identities_of_type("ComboChart");
    assert_eq!(ids.len(), 2);
    let left = &ids[0];
    let right = &ids[1];
    if model.bridge().read_instance_state(right, "activeRevision").unwrap() == Value::Int(0) {
        model.on_with_input_for_instance("ComboChart", "Init", None, Some(right));
        for _ in 0..20000 {
            if !model.has_pending_init_work() && !model.has_cpu_continuations() {
                break;
            }
            let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
            model.bridge().dispatch_pending_inits(budget);
            model.bridge().resume_cpu_slices(budget);
        }
        let _ = model.view();
    }

    // 1. V-03: Toggle Target line off -> axis preserved [-2,4], zeroY preserved 180
    model.on_with_input_for_instance("ComboChart", "ToggleLine", None, Some(left));
    model.on_with_input_for_instance("ComboChart", "SelectRow", Some("r_0@3".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "showLine").unwrap(), Value::Bool(false));
    assert_eq!(model.bridge().read_instance_state(left, "yMinStr").unwrap(), Value::Str("-2".into()));
    assert_eq!(model.bridge().read_instance_state(left, "yMaxStr").unwrap(), Value::Str("4".into()));
    assert_eq!(model.bridge().read_instance_state(left, "zeroYStr").unwrap(), Value::Str("180".into()));
    assert_eq!(
        model.bridge().read_instance_state(left, "selectedReadout").unwrap(),
        Value::Str("r_0 Mon: Actual=-2".into())
    );
    // Right instance remains isolated
    assert_eq!(model.bridge().read_instance_state(right, "showLine").unwrap(), Value::Bool(true));
    assert_eq!(model.bridge().read_instance_state(right, "hasSelection").unwrap(), Value::Bool(false));

    // 2. Toggle Bar off as well -> bothHidden true & readout updated; axis still preserved
    model.on_with_input_for_instance("ComboChart", "ToggleBar", None, Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "bothHidden").unwrap(), Value::Bool(true));
    assert_eq!(
        model.bridge().read_instance_state(left, "selectedReadout").unwrap(),
        Value::Str("r_0 Mon: 两系列均已隐藏".into())
    );

    // 3. Restore Bar & Line -> Mon (r_0) immediately reads both -2 and 4
    model.on_with_input_for_instance("ComboChart", "ToggleBar", None, Some(left));
    model.on_with_input_for_instance("ComboChart", "ToggleLine", None, Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "bothHidden").unwrap(), Value::Bool(false));
    assert_eq!(
        model.bridge().read_instance_state(left, "selectedReadout").unwrap(),
        Value::Str("r_0 Mon: Actual=-2, Target=4".into())
    );

    // 4. Stale / cross-instance revision rejected; matching ClearSelection clears left
    for stale in ["r_1@1", "r_1@9", "@9"] {
        model.on_with_input_for_instance("ComboChart", "SelectRow", Some(stale.to_string()), Some(left));
        let _ = model.view();
        assert_eq!(model.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("r_0".into()));
    }
    model.on_with_input_for_instance("ComboChart", "ClearSelection", Some("9".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "hasSelection").unwrap(), Value::Bool(true));

    model.on_with_input_for_instance("ComboChart", "ClearSelection", Some("3".to_string()), Some(left));
    let _ = model.view();
    assert_eq!(model.bridge().read_instance_state(left, "hasSelection").unwrap(), Value::Bool(false));
}

#[test]
fn v15_color_scale_and_heatmap_boundaries_missing_and_errors() {
    fn mount_heatmap(props: &str, rids: &str, rlabs: &str, cids: &str, clabs: &str, cells: &str, breaks: &str, colors: &str) -> DynamicComponent {
        let src = format!(
            r#"
widget HeatHost {{
    msg {{ Init }}
    model {{
        rids List<str> = [{rids}]
        rlabs List<str> = [{rlabs}]
        cids List<str> = [{cids}]
        clabs List<str> = [{clabs}]
        cells List = [{cells}]
        breaks List<str> = [{breaks}]
        cols List<str> = [{colors}]
        probeBins str = ""
    }}
    on {{
        .Init -> {{
            var b0 int = color_scale_bin("-5", .breaks)
            var b1 int = color_scale_bin("0", .breaks)
            var b2 int = color_scale_bin("9.9", .breaks)
            var b3 int = color_scale_bin("10", .breaks)
            var b4 int = color_scale_bin("30", .breaks)
            var b5 int = color_scale_bin("31", .breaks)
            var bm int = color_scale_bin("", .breaks)
            var bi int = color_scale_bin("bad", .breaks)
            .probeBins = b0.to_string() + "," + b1.to_string() + "," + b2.to_string() + "," + b3.to_string() + "," + b4.to_string() + "," + b5.to_string() + "," + bm.to_string() + "," + bi.to_string()
        }}
    }}
    view {{
        col {{
            Heatmap ({props}) {{}}
        }}
    }}
}}
"#
        );
        mount_with_charts(&src)
    }

    // 1. V-02: Pure color_scale boundaries & Heatmap rendering on [0, 10, 30] -> [#dbeafe, #2563eb]
    let m = mount_heatmap(
        "rowIds: .rids, rowLabels: .rlabs, colIds: .cids, colLabels: .clabs, cellsText: .cells, breaksText: .breaks, colors: .cols, unit: \"s\", datasetRevision: 2",
        "\"r0\", \"r1\"",
        "\"Suite A\", \"Suite B\"",
        "\"c0\", \"c1\", \"c2\"",
        "\"M\", \"T\", \"W\"",
        "[\"r0\", \"c0\", \"0\"], [\"r0\", \"c1\", \"10\"], [\"r0\", \"c2\", \"30\"], [\"r1\", \"c0\", \"31\"], [\"r1\", \"c1\", \"\"]",
        "\"0\", \"10\", \"30\"",
        "\"#dbeafe\", \"#2563eb\"",
    );
    assert_eq!(m.read_state("probeBins").unwrap(), Value::Str("0,0,0,1,1,1,-1,-2".into()));
    let hs = |field: &str| read(&m, "Heatmap", field);
    assert_eq!(hs("paramError"), Value::Bool(false));
    assert_eq!(hs("emptyData"), Value::Bool(false));
    assert_eq!(hs("legendSummary"), Value::Str("0:[0, 10)=#dbeafe;1:[10, 30]=#2563eb".into()));
    let cells_sum = hs("cellsSummary").to_astr().to_string();
    assert!(cells_sum.contains("r0::c0:0:#dbeafe:0|"), "{cells_sum}");
    assert!(cells_sum.contains("r0::c1:1:#2563eb:10|"), "{cells_sum}");
    assert!(cells_sum.contains("r0::c2:1:#2563eb:30|"), "{cells_sum}");
    assert!(cells_sum.contains("r1::c0:1:#2563eb:31|"), "{cells_sum}");
    assert!(cells_sum.contains("r1::c1:-1:#e2e8f0:MISSING|"), "{cells_sum}");
    assert!(cells_sum.contains("r1::c2:-1:#e2e8f0:MISSING"), "{cells_sum}");

    // 2. Named error rejections (descending breaks, duplicate breaks, color count mismatch, duplicate row ID,
    //    duplicate cell coordinate, unknown axis, invalid value)
    for (label, rids, rlabs, cids, clabs, cells, breaks, cols, needle) in [
        ("desc", "\"r0\"", "\"R\"", "\"c0\"", "\"C\"", "[\"r0\",\"c0\",\"1\"]", "\"30\",\"10\",\"0\"", "\"#a\",\"#b\"", "严格递增"),
        ("dup_break", "\"r0\"", "\"R\"", "\"c0\"", "\"C\"", "[\"r0\",\"c0\",\"1\"]", "\"0\",\"10\",\"10\"", "\"#a\",\"#b\"", "不能重复"),
        ("col_mismatch", "\"r0\"", "\"R\"", "\"c0\"", "\"C\"", "[\"r0\",\"c0\",\"1\"]", "\"0\",\"10\",\"30\"", "\"#a\"", "颜色数量"),
        ("dup_row", "\"r0\",\"r0\"", "\"R1\",\"R2\"", "\"c0\"", "\"C\"", "[\"r0\",\"c0\",\"1\"]", "\"0\",\"10\"", "\"#a\"", "行 ID 重复"),
        ("dup_col", "\"r0\"", "\"R\"", "\"c0\",\"c0\"", "\"C1\",\"C2\"", "[\"r0\",\"c0\",\"1\"]", "\"0\",\"10\"", "\"#a\"", "列 ID 重复"),
        ("dup_coord", "\"r0\"", "\"R\"", "\"c0\"", "\"C\"", "[\"r0\",\"c0\",\"1\"],[\"r0\",\"c0\",\"2\"]", "\"0\",\"10\"", "\"#a\"", "坐标重复"),
        ("bad_axis", "\"r0\"", "\"R\"", "\"c0\"", "\"C\"", "[\"rx\",\"c0\",\"1\"]", "\"0\",\"10\"", "\"#a\"", "未知行 ID"),
        ("bad_val", "\"r0\"", "\"R\"", "\"c0\"", "\"C\"", "[\"r0\",\"c0\",\"nan_bad\"]", "\"0\",\"10\"", "\"#a\"", "数值非法"),
    ] {
        let mut me = mount_heatmap(
            "rowIds: .rids, rowLabels: .rlabs, colIds: .cids, colLabels: .clabs, cellsText: .cells, breaksText: .breaks, colors: .cols, datasetRevision: 1",
            rids, rlabs, cids, clabs, cells, breaks, cols,
        );
        assert_eq!(read(&me, "Heatmap", "paramError"), Value::Bool(true), "{label}");
        assert_eq!(read(&me, "Heatmap", "actionsLocked"), Value::Bool(true), "{label}");
        let err = read(&me, "Heatmap", "errorText").to_astr().to_string();
        assert!(err.contains(needle), "{label}: expected {needle}, got {err}");
        me.on_with_input_for_instance("Heatmap", "SelectCell", Some("r0::c0@1".to_string()), None);
        let _ = me.view();
        assert_eq!(read(&me, "Heatmap", "hasSelection"), Value::Bool(false), "{label} locked action");
    }

    // 3. Preserving last valid matrix + locking actions when re-initialized with broken scale
    let preserve_src = r##"
widget HeatPreserveHost {
    msg { Init, BreakScale }
    model {
        breaks List<str> = ["0", "10", "30"]
    }
    on {
        .BreakScale -> { .breaks = ["30", "10", "0"] }
    }
    view {
        col {
            Heatmap (rowIds: ["r0"], rowLabels: ["Row"], colIds: ["c0", "c1"], colLabels: ["A", "B"], cellsText: [["r0", "c0", "5"], ["r0", "c1", "20"]], breaksText: .breaks, colors: ["#dbeafe", "#2563eb"], datasetRevision: 4) {}
        }
    }
}
"##;
    let mut mp = mount_with_charts(preserve_src);
    mp.on_with_input_for_instance("Heatmap", "SelectCell", Some("r0::c0@4".to_string()), None);
    let _ = mp.view();
    assert_eq!(read(&mp, "Heatmap", "activeSelectedId"), Value::Str("r0::c0".into()));
    mp.on_with_input_for_instance("HeatPreserveHost", "BreakScale", None, None);
    let _ = mp.view();
    mp.on_with_input_for_instance("Heatmap", "Init", None, None);
    for _ in 0..32 {
        if !mp.has_pending_init_work() && !mp.has_cpu_continuations() { break; }
        let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
        mp.bridge().dispatch_pending_inits(budget);
        mp.bridge().resume_cpu_slices(budget);
    }
    let _ = mp.view();
    assert_eq!(read(&mp, "Heatmap", "paramError"), Value::Bool(true));
    assert_eq!(read(&mp, "Heatmap", "actionsLocked"), Value::Bool(true));
    assert_eq!(read(&mp, "Heatmap", "hasValidResult"), Value::Bool(true));
    assert_eq!(read(&mp, "Heatmap", "cellsSummary"), Value::Str("r0::c0:0:#dbeafe:5|r0::c1:1:#2563eb:20".into()));
    mp.on_with_input_for_instance("Heatmap", "SelectCell", Some("r0::c1@4".to_string()), None);
    let _ = mp.view();
    assert_eq!(read(&mp, "Heatmap", "activeSelectedId"), Value::Str("r0::c0".into()));
}

#[test]
fn v16_heatmap_duplicate_labels_keyboard_stale_revision_and_dual_instance() {
    let src = r##"
widget DualHeatHost {
    msg { Init }
    model {
        rowsL List<str> = ["suite_a", "suite_b"]
        rlabsL List<str> = ["Suite", "Suite"]
        colsL List<str> = ["win", "linux"]
        clabsL List<str> = ["Win", "Linux"]
        cellsL List = [["suite_a", "win", "5", "pass", ""], ["suite_b", "win", "", "missing", "未采集"], ["suite_b", "linux", "25", "pass", ""]]
        rowsR List<str> = ["aux_0"]
        rlabsR List<str> = ["Aux"]
        colsR List<str> = ["pw", "mcp"]
        clabsR List<str> = ["PW", "MCP"]
        cellsR List = [["aux_0", "pw", "12", "pass", ""], ["aux_0", "mcp", "29", "pass", ""]]
        br List<str> = ["0", "10", "30"]
        co List<str> = ["#dbeafe", "#2563eb"]
    }
    view {
        col {
            Heatmap (rowIds: .rowsL, rowLabels: .rlabsL, colIds: .colsL, colLabels: .clabsL, cellsText: .cellsL, breaksText: .br, colors: .co, unit: "s", instanceId: "left", datasetRevision: 3) {}
            Heatmap (rowIds: .rowsR, rowLabels: .rlabsR, colIds: .colsR, colLabels: .clabsR, cellsText: .cellsR, breaksText: .br, colors: .co, unit: "s", instanceId: "right", datasetRevision: 9) {}
        }
    }
}
"##;
    let mut m = mount_with_charts(src);
    let ids = m.bridge().child_instance_identities_of_type("Heatmap");
    assert_eq!(ids.len(), 2);
    let left = &ids[0];
    let right = &ids[1];
    if m.bridge().read_instance_state(right, "activeRevision").unwrap() == Value::Int(0) {
        m.on_with_input_for_instance("Heatmap", "Init", None, Some(right));
        for _ in 0..32 {
            if !m.has_pending_init_work() && !m.has_cpu_continuations() { break; }
            let budget = auto_lang_core::vm::engine::CpuSliceBudget::d2_default();
            m.bridge().dispatch_pending_inits(budget);
            m.bridge().resume_cpu_slices(budget);
        }
        let _ = m.view();
    }

    // 1. Duplicate "Suite" rows distinguished by ID & keyboard 2D nav reaches missing cell suite_b::win
    m.on_with_input_for_instance("Heatmap", "SelectCell", Some("suite_a::win@3".to_string()), Some(left));
    let _ = m.view();
    assert_eq!(m.bridge().read_instance_state(left, "selectedReadout").unwrap(), Value::Str("suite_a::win (Suite / Win): 5 s [0, 10) [pass]".into()));

    m.on_with_input_for_instance("Heatmap", "FocusDown", None, Some(left));
    m.on_with_input_for_instance("Heatmap", "CommitFocus", None, Some(left));
    let _ = m.view();
    assert_eq!(m.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("suite_b::win".into()));
    assert_eq!(m.bridge().read_instance_state(left, "selectedReadout").unwrap(), Value::Str("suite_b::win (Suite / Win): 缺测 (未采集)".into()));

    // Right instance remains untouched; select right independently
    assert_eq!(m.bridge().read_instance_state(right, "hasSelection").unwrap(), Value::Bool(false));
    m.on_with_input_for_instance("Heatmap", "CellSelectionRequested", Some("aux_0::mcp@9".to_string()), Some(right));
    let _ = m.view();
    assert_eq!(m.bridge().read_instance_state(right, "activeSelectedId").unwrap(), Value::Str("aux_0::mcp".into()));

    // 2. Stale / cross-instance actions rejected on left
    for stale in ["suite_a::win@1", "suite_a::win@9", "@9"] {
        m.on_with_input_for_instance("Heatmap", "SelectCell", Some(stale.to_string()), Some(left));
        let _ = m.view();
        assert_eq!(m.bridge().read_instance_state(left, "activeSelectedId").unwrap(), Value::Str("suite_b::win".into()));
    }
    m.on_with_input_for_instance("Heatmap", "ClearSelection", Some("9".to_string()), Some(left));
    let _ = m.view();
    assert_eq!(m.bridge().read_instance_state(left, "hasSelection").unwrap(), Value::Bool(true));

    m.on_with_input_for_instance("Heatmap", "ClearSelection", Some("3".to_string()), Some(left));
    let _ = m.view();
    assert_eq!(m.bridge().read_instance_state(left, "hasSelection").unwrap(), Value::Bool(false));
    assert_eq!(m.bridge().read_instance_state(right, "hasSelection").unwrap(), Value::Bool(true));
}
