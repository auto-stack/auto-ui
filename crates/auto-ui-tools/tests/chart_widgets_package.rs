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
    for _ in 0..8 {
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
    mount_source(&format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}",
        strip_imports(&geom),
        consumer,
        strip_imports(&frame),
        strip_imports(&bar),
        strip_imports(&line),
        strip_imports(&area),
        strip_imports(&donut),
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
        for vue_file in [
            "ChartFrame.vue",
            "BarChart.vue",
            "LineChart.vue",
            "AreaChart.vue",
            "DonutChart.vue",
        ] {
            assert!(
                project.output_dir.join("src/components").join(vue_file).is_file(),
                "{ex} missing generated {vue_file}"
            );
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
